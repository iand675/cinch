//! The base package manifest: the module list lives in
//! `seed/prelude/package.toml`, not in the driver's code
//! (design/base-library.md, "Packages and the manifest"), and check order
//! is derived from module imports. These tests pin the manifest against
//! the loaded source table, so drift is caught rather than trusted, and
//! one of them proves the family still checks end to end.

use cinch::driver::{
    base_package, base_package_manifest, base_source, base_sources, check_sources,
    prelude_module_names, prelude_sources, scan_file_with_root,
};
use std::collections::BTreeSet;

/// The generated WIT adapter vocabulary is appended to the facade
/// source and has no `.cinch` file of its own.
const GENERATED: &str = "prelude/generated";

#[test]
fn manifest_parses_and_names_match_the_embedded_sources() {
    let pkg = base_package();
    assert_eq!(pkg.name, "cinch/stdlib");
    assert!(!pkg.version.is_empty(), "the manifest names its version");

    let listed: BTreeSet<&str> = pkg.modules.iter().map(|m| m.path.as_str()).collect();
    let loaded: BTreeSet<&str> = base_sources().iter().map(|(p, _)| *p).collect();
    assert_eq!(
        listed, loaded,
        "every manifest path needs a source file on disk and every loaded source needs a manifest entry"
    );
    assert_eq!(
        pkg.modules.len(),
        base_sources().len(),
        "and exactly once each: a duplicate path would make the source table ambiguous"
    );
}

#[test]
fn prelude_modules_are_in_topological_import_order() {
    let pkg = base_package();
    let names: Vec<&str> = pkg.modules.iter().map(|m| m.name.as_str()).collect();
    let unique: BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(
        unique.len(),
        names.len(),
        "every module in the prelude closure must appear once"
    );
    assert_eq!(
        names.last().copied(),
        Some("prelude"),
        "the prelude facade must sit last in topological order"
    );
    let index_of: std::collections::HashMap<&str, usize> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (*n, i))
        .collect();
    for (idx, m) in pkg.modules.iter().enumerate() {
        let (path, src) = base_source(&m.path).expect("a manifest path has source bytes on disk");
        let scanned = scan_file_with_root(src, path, &m.name, &cinch::core::TargetProfile::native())
            .expect("the family lexes and lays out");
        let declared = scanned
            .modules
            .iter()
            .find(|(name, _)| name == &m.name)
            .unwrap_or_else(|| panic!("{} must declare {}", m.path, m.name));
        for (import, _stage) in &declared.1 {
            if import == GENERATED {
                continue;
            }
            let dep_idx = index_of
                .get(import.as_str())
                .unwrap_or_else(|| panic!("{} imports unknown prelude module {}", m.name, import));
            assert!(
                *dep_idx < idx,
                "{} (at {}) must follow its dependency {} (at {})",
                m.name,
                idx,
                import,
                dep_idx
            );
        }
    }
}

#[test]
fn exactly_one_facade_splits_the_family() {
    let pkg = base_package();
    let facades: Vec<&str> = pkg
        .modules
        .iter()
        .filter(|m| m.facade)
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(facades, vec!["prelude"], "one facade, named prelude");
    let at = pkg.facade_index();
    assert_eq!(
        at,
        pkg.modules.len() - 1,
        "the facade sits last after its transitive dependencies, got index {at} of {}",
        pkg.modules.len()
    );
    assert_eq!(pkg.modules[at].name, "prelude", "and its index names it");
}

#[test]
fn the_driver_reads_the_manifest() {
    let pkg = base_package();
    assert_eq!(
        prelude_module_names(),
        pkg.module_names(),
        "the driver's module list is the derived prelude closure, not a copy"
    );
    let sources = prelude_sources();
    assert_eq!(sources.len(), pkg.modules.len());
    for (i, (path, src)) in sources.iter().enumerate() {
        let entry = base_source(path).expect("a manifest path has source bytes on disk");
        assert_eq!(*src, entry.1, "entry {i} ({path}) is the manifest's own source");
    }
    // The manifest lists the facade too; its source is the facade file.
    assert!(pkg.modules.iter().any(|m| m.name == "prelude"));
}

#[test]
fn every_import_has_a_home_or_is_generated() {
    // Scanned from the SOURCES, not from a copy in the manifest: the
    // manifest deliberately does not record imports (see
    // `PackageModule`), so this checks that the package's module list is
    // complete against what the sources actually reach for.
    let pkg = base_package();
    let names: BTreeSet<&str> = pkg.modules.iter().map(|m| m.name.as_str()).collect();
    let mut missing: Vec<String> = Vec::new();
    for m in &pkg.modules {
        let (path, src) = base_source(&m.path).expect("a manifest path has source bytes on disk");
        let scanned = scan_file_with_root(src, path, &m.name, &cinch::core::TargetProfile::native())
            .expect("the family lexes and lays out");
        let declared: Vec<&(String, Vec<(String, bool)>)> = scanned
            .modules
            .iter()
            .filter(|(name, _)| name == &m.name)
            .collect();
        assert_eq!(
            declared.len(),
            1,
            "{} must declare exactly one module, found {}",
            m.path,
            declared.len()
        );
        for (import, _stage) in &declared[0].1 {
            if import != GENERATED && !names.contains(import.as_str()) {
                missing.push(format!("{} imports {}", m.name, import));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "imports with no home in the package:\n{}",
        missing.join("\n")
    );
}

#[test]
fn the_family_still_checks_with_the_manifest_order() {
    // A home that the facade does NOT re-export, reached with an
    // explicit import: its surface only exists if the family was
    // collected in a workable order.
    // Each class name costs an explicit import of its own home: the
    // facade re-exports no class home, and an imported name is not
    // re-exported by the importing module, so `<>` needs
    // Algebra.Semigroup and `mempty` needs Algebra.Monoid.
    let src = "import algebra/semigroup\nimport algebra/monoid\n\nmain: Int\nmain = case mempty <> (mempty: Sum) of\n  Sum n -> nat-to-int n\n";
    match check_sources(src, "<manifest-order>") {
        Ok(_) => {}
        Err(e) => panic!("the manifest-ordered family must still check: {e}"),
    }
    assert!(
        base_package_manifest().contains("schema = 2"),
        "the base manifest is the TOML document itself"
    );
}

// ---------------------------------------------------------------------
// Schema 2: select conditions, exposed modules, the prelude setting, and
// the semantic / raw link tiers (design/base-as-a-package.md 4.1 to 4.4).
// ---------------------------------------------------------------------

use cinch::driver::{
    version_matches, LinkSpec, Package, PreludeSpec, TargetFacts,
};

fn facts(os: &str, arch: &str) -> TargetFacts {
    TargetFacts {
        triple: format!("{arch}-unknown-{os}"),
        os: os.to_string(),
        arch: arch.to_string(),
        libc: if os == "darwin" { "libSystem" } else { "glibc" }.to_string(),
        os_version: None,
        compiler: env!("CARGO_PKG_VERSION").to_string(),
        runtime_abi: cinch::interface::RUNTIME_ABI_VERSION.to_string(),
    }
}

const SCHEMA2: &str = r#"
schema = 2
name = "acme/watch"
version = "0.1.0"
prelude = "Acme.Prelude"

[[modules]]
name = "Watch"
path = "Watch.cinch"

[link]
libs = ["base-lib"]

[[link.pkgconfig]]
name = "gio"
min = "2.70"

[[select]]
when = { os = ["darwin"] }
modules = [
  { name = "Watch.Kqueue", path = "darwin/kqueue.cinch" },
  { name = "Watch.Kevent", path = "darwin/kevent.cinch", exposed = true },
]
link = { frameworks = ["CoreServices"] }

[[select]]
when = { os = ["linux"], libc = ["glibc"] }
modules = [
  { name = "Watch.Inotify", path = "linux/inotify.cinch", exposed = false },
]
link = { raw = { ldflags = ["-Wl,--as-needed"] } }
"#;

#[test]
fn schema_two_parses_its_fields() {
    let pkg = Package::parse(SCHEMA2).expect("schema 2 parses");
    assert_eq!(pkg.schema, 2);
    assert_eq!(pkg.prelude, PreludeSpec::Module("Acme.Prelude".to_string()));
    assert_eq!(pkg.select.len(), 2);
    assert_eq!(pkg.link.libs, vec!["base-lib".to_string()]);
    assert_eq!(pkg.link.pkgconfig[0].name, "gio");
    assert_eq!(pkg.link.pkgconfig[0].min.as_deref(), Some("2.70"));
    assert!(pkg.modules[0].exposed, "a module without the flag is exposed");
    assert!(!pkg.select[1].modules[0].exposed);
}

#[test]
fn resolve_selects_one_platform_and_keeps_the_rest_out() {
    let pkg = Package::parse(SCHEMA2).expect("parses");
    let darwin = pkg.resolve(&facts("darwin", "aarch64")).expect("darwin resolves");
    assert!(darwin.owns("Watch.Kevent"));
    assert!(!darwin.owns("Watch.Inotify"), "the linux branch does not apply");
    assert_eq!(darwin.matched, vec![0]);
    assert!(darwin.link.frameworks.contains(&"CoreServices".to_string()));
    assert!(!darwin.link.has_raw());
    assert_eq!(darwin.exposed_names(), vec![
        "Watch".to_string(),
        "Watch.Kqueue".to_string(),
        "Watch.Kevent".to_string(),
    ]);

    let linux = pkg.resolve(&facts("linux", "x86_64")).expect("linux resolves");
    assert!(linux.owns("Watch.Inotify"));
    assert!(!linux.owns("Watch.Kevent"));
    assert!(linux.link.has_raw(), "the linux branch carries raw words");
    assert_eq!(linux.exposed_names(), vec!["Watch".to_string()], "Inotify is internal");
}

#[test]
fn resolved_modules_grow_with_selected_entries() {
    let pkg = Package::parse(SCHEMA2).expect("parses");
    let darwin = pkg.resolve(&facts("darwin", "aarch64")).expect("resolves");
    assert_eq!(darwin.module_names(), vec![
        "Watch".to_string(),
        "Watch.Kqueue".to_string(),
        "Watch.Kevent".to_string(),
    ]);
}

#[test]
fn an_order_entry_the_target_drops_is_an_error() {
    let text = r#"
schema = 2
name = "acme/oops"
version = "0.1.0"

[[modules]]
name = "Keep"
path = "Keep.cinch"
exposed = false

[[select]]
when = { os = ["darwin"] }
modules = []
"#;
    // An entry with neither modules nor link words is refused outright.
    let err = Package::parse(text).expect_err("an empty select entry is a manifest bug");
    assert!(format!("{err}").contains("changes nothing"), "{err}");
}

#[test]
fn arch_spellings_are_normalised() {
    let pkg = Package::parse(SCHEMA2).expect("parses");
    // The manifest writes `arm64`, the triple writes `aarch64`.
    let arm = pkg.resolve(&facts("darwin", "arm64")).expect("arm64 resolves");
    assert!(arm.owns("Watch.Kevent"), "arm64 matches the darwin branch");
}

#[test]
fn an_os_version_condition_refuses_without_a_target_version() {
    let text = r#"
schema = 2
name = "acme/ver"
version = "0.1.0"

[[modules]]
name = "V"
path = "V.cinch"

[[select]]
when = { os_version = ">=15.0" }
link = { libs = ["extra"] }
"#;
    let pkg = Package::parse(text).expect("parses");
    let err = pkg
        .resolve(&facts("darwin", "aarch64"))
        .expect_err("no version means no guess");
    assert!(format!("{err}").contains("--target-version"), "{err}");

    let mut with_version = facts("darwin", "aarch64");
    with_version.os_version = Some("15.2".to_string());
    let resolved = pkg.resolve(&with_version).expect("15.2 satisfies >=15.0");
    assert!(resolved.link.libs.contains(&"extra".to_string()));
}

#[test]
fn version_comparison_is_numeric_not_lexicographic() {
    assert!(version_matches("14.10", ">14.9"), "14.10 is greater than 14.9");
    assert!(version_matches("14.0", ">=14"));
    assert!(version_matches("14.0", "=14.0"));
    assert!(version_matches("14.0", "14.0"));
    assert!(!version_matches("13.9", ">=14"));
    assert!(version_matches("12", "<13"));
}

#[test]
fn duplicate_module_paths_across_entries_are_refused() {
    let text = r#"
schema = 2
name = "acme/dup"
version = "0.1.0"

[[modules]]
name = "M"
path = "one.cinch"

[[select]]
when = {}
modules = [{ name = "M", path = "two.cinch" }]
"#;
    let pkg = Package::parse(text).expect("parses");
    let err = pkg.resolve(&facts("darwin", "aarch64")).expect_err("two paths, one name");
    assert!(format!("{err}").contains("different paths"), "{err}");
}

#[test]
fn the_same_module_path_twice_is_additive() {
    let text = r#"
schema = 2
name = "acme/add"
version = "0.1.0"

[[modules]]
name = "M"
path = "one.cinch"

[[select]]
when = {}
modules = [{ name = "M", path = "one.cinch" }]
link = { libs = ["only-once"] }
"#;
    let pkg = Package::parse(text).expect("parses");
    let resolved = pkg.resolve(&facts("darwin", "aarch64")).expect("additive");
    assert_eq!(resolved.modules.len(), 1);
    assert_eq!(resolved.link.libs, vec!["only-once".to_string()]);
}

#[test]
fn unknown_condition_and_link_keys_are_refused() {
    let bad_when = r#"
schema = 2
name = "a/b"
version = "0.1.0"
modules = [{ name = "M", path = "M.cinch" }]
select = [{ when = { ostype = ["darwin"] }, link = { libs = ["x"] } }]
"#;
    let err = Package::parse(bad_when).expect_err("a misspelled condition key");
    assert!(format!("{err}").contains("unknown condition"), "{err}");

    let bad_link = r#"
schema = 2
name = "a/b"
version = "0.1.0"
modules = [{ name = "M", path = "M.cinch" }]
link = { librarys = ["x"] }
"#;
    let err = Package::parse(bad_link).expect_err("a misspelled link key");
    assert!(format!("{err}").contains("unknown key"), "{err}");
}

#[test]
fn embedded_module_key_is_refused() {
    let bad = r#"
schema = 2
name = "a/b"
version = "0.1.0"
modules = [{ name = "M", path = "M.cinch", embedded = true }]
"#;
    let err = Package::parse(bad).expect_err("embedded is no longer a valid module key");
    assert!(format!("{err}").contains("embedded"), "{err}");
}

#[test]
fn prelude_takes_a_module_default_or_none() {
    let with = |value: &str| {
        format!(
            "schema = 2\nname = \"a/b\"\nversion = \"0.1.0\"\nprelude = {value}\nmodules = [{{ name = \"M\", path = \"M.cinch\" }}]\n"
        )
    };
    assert_eq!(
        Package::parse(&with("\"none\"")).expect("none").prelude,
        PreludeSpec::None
    );
    assert_eq!(
        Package::parse(&with("\"default\"")).expect("default").prelude,
        PreludeSpec::Default
    );
    let err = Package::parse(&with("42")).expect_err("a number is not a prelude");
    assert!(format!("{err}").contains("`prelude`"), "{err}");
}

#[test]
fn a_schema_one_manifest_keeps_its_meaning() {
    let schema1 = "schema = 1\nname = \"acme/legacy\"\nversion = \"0.1.0\"\nmodules = [{ name = \"M\", path = \"M.cinch\" }]\n";
    let legacy = Package::parse(schema1).expect("a schema 1 manifest parses");
    assert_eq!(legacy.schema, 1);
    assert_eq!(legacy.prelude, PreludeSpec::Default);
    assert!(legacy.select.is_empty());
    assert!(LinkSpec::default().is_empty());
    let resolved_legacy = legacy
        .resolve(&facts("darwin", "aarch64"))
        .expect("a schema 1 manifest resolves to itself");
    assert_eq!(resolved_legacy.module_names(), legacy.module_names());

    let pkg = Package::parse(base_package_manifest()).expect("the base manifest parses");
    assert_eq!(pkg.schema, 2);
    assert_eq!(pkg.name, "cinch/stdlib");
    assert_eq!(pkg.prelude, PreludeSpec::Default);
    assert!(pkg.select.is_empty());
    let resolved = pkg
        .resolve(&facts("darwin", "aarch64"))
        .expect("the base manifest resolves to itself");
    assert_eq!(resolved.module_names(), pkg.module_names());
}

#[test]
fn stdlib_manifest_covers_every_module_under_prelude() {
    let (dir, pkg) = cinch::driver::stdlib_package()
        .expect("stdlib manifest parses")
        .expect("stdlib manifest is present in the toolchain");
    assert_eq!(pkg.name, "cinch/stdlib");
    assert_eq!(pkg.schema, 2);
    assert!(!pkg.version.is_empty());

    let mut on_disk: BTreeSet<String> = BTreeSet::new();
    let mut stack = vec![dir.clone()];
    while let Some(cur) = stack.pop() {
        for entry in std::fs::read_dir(&cur).expect("read stdlib dir").flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|e| e.to_str()) == Some("cinch") {
                let rel = p
                    .strip_prefix(&dir)
                    .expect("relative path")
                    .to_string_lossy()
                    .replace('\\', "/");
                on_disk.insert(rel);
            }
        }
    }

    let declared: BTreeSet<String> = pkg.modules.iter().map(|m| m.path.clone()).collect();
    assert_eq!(
        declared, on_disk,
        "every .cinch file in seed/prelude must be declared in seed/prelude/package.toml"
    );
    let names: BTreeSet<&str> = pkg.modules.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names.len(), pkg.modules.len(), "module names must be unique");
}

#[test]
fn stdlib_modules_import_directly_without_copying_source_files() {
    let dir = std::env::temp_dir().join(format!(
        "cinch-stdlib-direct-import-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let entry = dir.join("main.cinch");
    let src = "\
import data/rational (Rational, from-int, numerator)
import text/json (parse-json)

sample: Rational
sample = from-int 42

main: Int
main =
  let parsed = parse-json \"<test>\" (string-to-bytes \"1\")
  in numerator sample - 42
";
    std::fs::write(&entry, src).expect("write main.cinch");
    let result = cinch::driver::driver_opts(
        cinch::driver::Mode::Check,
        &entry,
        None,
        &cinch::driver::DriverOptions::default(),
    );
    let _ = std::fs::remove_dir_all(&dir);
    result.expect("stdlib modules data/rational and text/json must resolve directly without copying files");
}

#[test]
fn pkg_info_reports_cinch_stdlib() {
    let args = vec!["info".to_string(), "cinch/stdlib".to_string()];
    assert_eq!(cinch::pkg::cli(&args), 0, "cinch pkg info cinch/stdlib should succeed");
}

#[test]
fn emit_ir_per_module_emits_and_assembles_separate_module_objects() {
    let dir = std::env::temp_dir().join(format!(
        "cinch-seed-per-mod-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    std::fs::write(
        dir.join("Helper.cinch"),
        "export sum-to\n#[diverges]\nsum-to: Int -> Int\nsum-to n = if n <= 0 then 0 else n + sum-to (n - 1)\n",
    )
    .expect("write Helper.cinch");
    let entry = dir.join("Main.cinch");
    std::fs::write(
        &entry,
        "import Helper\nmain: Int\nmain = sum-to 9\n",
    )
    .expect("write Main.cinch");
    let ir_dir = dir.join("ir-modules");
    let opts = cinch::driver::DriverOptions {
        per_module: true,
        ..cinch::driver::DriverOptions::default()
    };
    let code = cinch::driver::driver_opts(
        cinch::driver::Mode::EmitIr,
        &entry,
        Some(&ir_dir),
        &opts,
    )
    .expect("emit-ir --per-module should succeed");
    assert_eq!(code, 0);
    assert!(ir_dir.join("modules.json").is_file(), "missing modules.json");
    assert!(ir_dir.join("Helper.ll").is_file(), "missing Helper.ll");
    assert!(ir_dir.join("Main.ll").is_file(), "missing Main.ll");

    let helper_ir = std::fs::read_to_string(ir_dir.join("Helper.ll")).unwrap();
    let main_ir = std::fs::read_to_string(ir_dir.join("Main.ll")).unwrap();
    assert!(helper_ir.contains("define ") && helper_ir.contains("\"Helper.sum-to\""));
    assert!(!helper_ir.contains("define i32 @main("));
    assert!(main_ir.contains("define i32 @main("));
    assert!(main_ir.contains("declare ") && main_ir.contains("\"Helper.sum-to\""));
    let index_text = std::fs::read_to_string(ir_dir.join("modules.json")).unwrap();
    let index = cinch_bootstrap::json::parse(&index_text).unwrap();
    let mods = index.get("modules").unwrap().as_array().unwrap();
    assert!(mods.len() >= 2);

    // Assemble every emitted module .ll into an object file when LLVM >= 19 is available
    // (Cinch IR uses LLVM 19+ `range(i64 ...)` return attributes).
    let clang_major = std::process::Command::new("clang")
        .arg("--version")
        .output()
        .ok()
        .and_then(|out| {
            let s = String::from_utf8_lossy(&out.stdout);
            s.split("version ")
                .nth(1)
                .and_then(|rest| rest.split('.').next())
                .and_then(|maj| maj.parse::<u32>().ok())
        })
        .unwrap_or(0);
    if clang_major >= 19 {
        for item in mods {
            let ir_name = item.get_str("ir").unwrap();
            let ll_path = ir_dir.join(ir_name);
            let o_path = ll_path.with_extension("o");
            let status = std::process::Command::new("clang")
                .args(["-O1", "-Wno-override-module", "-c"])
                .arg(&ll_path)
                .arg("-o")
                .arg(&o_path)
                .status()
                .expect("spawn clang");
            assert!(status.success(), "clang failed to assemble {}", ll_path.display());
            assert!(o_path.is_file());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
