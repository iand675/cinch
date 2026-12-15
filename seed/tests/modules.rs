//! Multi-file modules, compiled interface metadata, and artifact manifests.
//! These tests drive the real CLI pipeline (project loading, per-module
//! interfaces, chain and coherence checks, linking with the Rust runtime).

mod common;

use cinch::driver::Mode;
use std::path::{Path, PathBuf};

fn write_project(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cinch_modtest_{}_{}",
        std::process::id(),
        files.as_ptr() as usize
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (name, src) in files {
        std::fs::write(dir.join(name), src).expect("write module");
    }
    dir
}

fn run_entry(dir: &Path, entry: &str) -> Result<i32, String> {
    common::drive(Mode::Run, dir, entry, None)
}

fn check_entry(dir: &Path, entry: &str) -> Result<(), String> {
    common::check(dir, entry)
}

fn assert_manifest(dir: &Path, entry: &str, modules: &[&str]) {
    let build = dir.join("build");
    let manifest = std::fs::read_to_string(build.join(format!("{entry}.manifest.json")))
        .expect("checked build manifest");
    let manifest: serde_json::Value = serde_json::from_str(&manifest).expect("parse build manifest");
    assert_eq!(manifest["entry"], entry);
    assert_eq!(
        manifest["runtime_abi"].as_u64(),
        Some(u64::from(cinch::interface::RUNTIME_ABI_VERSION))
    );
    let dependencies = manifest["modules"].as_array().expect("manifest module identities");
    for module in modules {
        let iface = common::project_interface(dir, entry, module);
        let hashes: Vec<_> = dependencies.iter().filter(|row| row["module"] == *module)
            .map(|row| row["iface_hash"].as_str().expect("manifest interface hash"))
            .collect();
        assert_eq!(hashes, [iface.iface_hash()], "{module}");
    }
}

#[test]
fn multi_file_module_links_and_runs() {
    let dir = write_project(&[
        (
            "Lib.cinch",
            common::cinch_corpus::source("modules", "multi_file_module_links_and_runs"),
        ),
        (
            "Main.cinch",
            common::cinch_corpus::source("modules", "multi_file_module_links_and_runs_2"),
        ),
    ]);
    let code = run_entry(&dir, "Main.cinch").expect("multi-file run");
    assert_eq!(code, 0);
    // Per-module interfaces and the artifact manifest are written.
    for f in ["build/Main.cpk", "build/Main.manifest.json"] {
        assert!(dir.join(f).exists(), "missing artifact {f}");
    }
    let lib_iface = common::project_interface(&dir, "Main.cinch", "Lib").to_json();
    assert!(lib_iface.contains("\"module\":\"Lib\""), "{lib_iface}");
    assert!(lib_iface.contains("Lib.double"), "{lib_iface}");
    assert_manifest(&dir, "Main", &["Lib", "Main"]);
}

#[test]
fn imported_fixity_is_visible() {
    let dir = write_project(&[
        (
            "Ops.cinch",
            common::cinch_corpus::source("modules", "imported_fixity_is_visible"),
        ),
        (
            "Main.cinch",
            common::cinch_corpus::source("modules", "imported_fixity_is_visible_2"),
        ),
    ]);
    let code = run_entry(&dir, "Main.cinch").expect("fixity run");
    assert_eq!(code, 0);
}

#[test]
fn instance_coherence_across_modules() {
    let dir = write_project(&[
        (
            "A.cinch",
            common::cinch_corpus::source("modules", "instance_coherence_across_modules"),
        ),
        (
            "B.cinch",
            common::cinch_corpus::source("modules", "instance_coherence_across_modules_2"),
        ),
        (
            "Main.cinch",
            common::cinch_corpus::source("modules", "instance_coherence_across_modules_3"),
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("coherence");
    assert!(err.contains("ambiguous instance"), "{err}");
}

#[test]
fn instance_coherence_keeps_generic_heads_in_nominal_buckets() {
    let header = common::cinch_corpus::source("modules", "instance_coherence_keeps_generic_heads_in_nominal_buckets");
    let alpha = common::cinch_corpus::source("modules", "instance_coherence_keeps_generic_heads_in_nominal_buckets_alpha");
    let beta = common::cinch_corpus::source("modules", "instance_coherence_keeps_generic_heads_in_nominal_buckets_beta");
    let generic = common::cinch_corpus::source("modules", "instance_coherence_keeps_generic_heads_in_nominal_buckets_generic");
    for (first, second, conflict) in [(alpha, beta, false), (alpha, generic, true), (generic, beta, true)] {
        let source = format!("{header}{first}{second}");
        let dir = write_project(&[("Main.cinch", &source)]);
        let result = check_entry(&dir, "Main.cinch");
        if conflict {
            let err = result.expect_err("the generic head overlaps the nominal head");
            assert!(err.contains("ambiguous instance"), "{err}");
        } else {
            result.expect("distinct nominal heads coexist");
        }
    }
}

#[test]
fn instance_coherence_checks_flexible_peers_in_later_argument_positions() {
    let header = common::cinch_corpus::source("modules", "instance_coherence_checks_flexible_peers_in_later_argument_positions");
    let dir = write_project(&[("Main.cinch", header)]);
    check_entry(&dir, "Main.cinch").expect("the later nominal argument distinguishes the instances");

    let generic = common::cinch_corpus::source("modules", "instance_coherence_checks_flexible_peers_in_later_argument_positions_generic");
    std::fs::write(dir.join("Main.cinch"), format!("{header}{generic}")).unwrap();
    let err = check_entry(&dir, "Main.cinch").expect_err("the flexible later argument can overlap");
    assert!(err.contains("FitAlpha and FitAny have unifiable targets"), "{err}");
}

#[test]
fn import_cycle_is_rejected() {
    let dir = write_project(&[
        (
            "A.cinch",
            common::cinch_corpus::source("modules", "import_cycle_is_rejected"),
        ),
        (
            "B.cinch",
            common::cinch_corpus::source("modules", "import_cycle_is_rejected_2"),
        ),
        (
            "Main.cinch",
            common::cinch_corpus::source("modules", "import_cycle_is_rejected_3"),
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("cycle");
    assert!(err.contains("cycle"), "{err}");
}

#[test]
fn missing_import_file_is_named() {
    let dir = write_project(&[(
        "Main.cinch",
        common::cinch_corpus::source("modules", "missing_import_file_is_named"),
    )]);
    let err = check_entry(&dir, "Main.cinch").expect_err("missing");
    assert!(err.contains("Ghost"), "{err}");
}

#[test]
fn imported_module_is_resolved_by_declaration() {
    // The staging slice supersedes the file-stem rule (decision D42):
    // `import X` resolves to a module of an already loaded file, then to
    // `X.cinch`, then to a unique `module X` beside the entry. `Lib.cinch`
    // declaring only `Wrong` provides no `Lib`, and `import Wrong` finds
    // it through the directory scan.
    let dir = write_project(&[
        (
            "Lib.cinch",
            common::cinch_corpus::source("modules", "imported_module_is_resolved_by_declaration"),
        ),
        (
            "Main.cinch",
            common::cinch_corpus::source("modules", "imported_module_is_resolved_by_declaration_2"),
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("no module Lib");
    assert!(err.contains("Lib"), "{err}");
    let dir = write_project(&[
        (
            "Lib.cinch",
            common::cinch_corpus::source("modules", "imported_module_is_resolved_by_declaration_3"),
        ),
        (
            "Main.cinch",
            common::cinch_corpus::source("modules", "imported_module_is_resolved_by_declaration_4"),
        ),
    ]);
    let code = run_entry(&dir, "Main.cinch").expect("directory-scan resolution");
    assert_eq!(code, 1);
}

#[test]
fn entry_module_name_is_free() {
    // The examples are `fib.cinch` declaring `module Main`; the entry is not
    // resolved by name, so its declared module may differ from its stem.
    let dir = write_project(&[(
        "smoke.cinch",
        common::cinch_corpus::source("modules", "entry_module_name_is_free"),
    )]);
    let code = run_entry(&dir, "smoke.cinch").expect("free entry name");
    assert_eq!(code, 7);
}

#[test]
fn multi_module_file_links_and_runs() {
    // The staging slice supersedes the one-module-per-file rule: one
    // source file may declare several modules, and they reference each
    // other across the blocks.
    let dir = write_project(&[(
        "Main.cinch",
        common::cinch_corpus::source("modules", "multi_module_file_links_and_runs"),
    )]);
    let code = run_entry(&dir, "Main.cinch").expect("multi-module file run");
    assert_eq!(code, 0);
    assert!(dir.join("build/Main.cpk").is_file());
    assert_manifest(&dir, "Main", &["Lib", "Main"]);
}

#[test]
fn a_module_can_import_a_signature_declared_later_in_the_same_file() {
    let dir = write_project(&[(common::cinch_corpus::source("modules", "a_module_can_import_a_signature_declared_later_in_the_same_file"), "module main\n  import LocalSignature (Echo, echo)\n  instance IntEcho: Echo Int\n    echo x = x + 1\n  main: Int\n  main = if echo 18446744073709551616 == 18446744073709551617 then 213 else 1\nmodule LocalSignature\n  export Echo, echo\n  signature Echo a\n    echo: a -> a\n")]);
    assert_eq!(run_entry(&dir, "Main.cinch").expect("dependency before its importer"), 213);
    let main = common::project_interface(&dir, "Main.cinch", "Main");
    assert!(main.imports.iter().any(|dependency| dependency.module == "LocalSignature"));
}

#[test]
fn imported_instance_is_used_by_the_importer() {
    // The instance lives in Lib; Main resolves `==` on Lib's type through it.
    let dir = write_project(&[
        (
            "Lib.cinch",
            common::cinch_corpus::source("modules", "imported_instance_is_used_by_the_importer"),
        ),
        (
            "Main.cinch",
            common::cinch_corpus::source("modules", "imported_instance_is_used_by_the_importer_2"),
        ),
    ]);
    let code = run_entry(&dir, "Main.cinch").expect("cross-module instance");
    assert_eq!(code, 0);
}

#[test]
fn interface_round_trips_through_disk() {
    // The written .cinchif must parse back and keep its identity.
    let dir = write_project(&[(
        "Main.cinch",
        common::cinch_corpus::source("modules", "interface_round_trips_through_disk"),
    )]);
    check_entry(&dir, "Main.cinch").expect("check");
    let text = common::project_interface(&dir, "Main.cinch", "Main").to_json();
    let iface = cinch::interface::Iface::from_json(&text).expect("parse written iface");
    assert_eq!(iface.module, "Main");
    assert!(iface.exports.values.iter().any(|v| v.name == "main"));
}

#[test]
fn a_failure_in_a_sibling_module_names_its_file() {
    // A `Span` carries only a line and a column (`lexer::Span`), so before the
    // checker attached a module's file to its failure, a collect or check
    // error in a module other than the entry reported a bare position: with
    // six ladder modules in one compile, `812:13: constructor POk expects 2
    // field patterns, got 1` gave no way to tell which module raised it.
    let dir = write_project(&[
        (
            "Lib.cinch",
            common::cinch_corpus::source("modules", "a_failure_in_a_sibling_module_names_its_file"),
        ),
        (
            "Main.cinch",
            common::cinch_corpus::source("modules", "a_failure_in_a_sibling_module_names_its_file_2"),
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("the sibling module is broken");
    assert!(
        err.contains("(in "),
        "the failure does not name the module it happened in: {err}"
    );
    assert!(
        err.contains("Lib.cinch"),
        "the failure does not name the failing module: {err}"
    );
    assert!(
        !err.contains("Main.cinch"),
        "the failure blames the entry instead of the failing module: {err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The two modules a hiding import is tested against: both export
/// `shared`, and `A` exports an operator with a fixity beside it.
fn hiding_sources() -> [(&'static str, &'static str); 2] {
    [
        ("A.cinch", common::cinch_corpus::source("modules", "hiding_sources")),
        ("B.cinch", common::cinch_corpus::source("modules", "hiding_sources_2")),
    ]
}

fn hiding_project(main: &'static str) -> PathBuf {
    write_project(&[hiding_sources()[0], hiding_sources()[1], ("Main.cinch", main)])
}

/// Two imports that export one name collide. `hiding` leaves one of them
/// out, so the bare name is the other module's and the rest of the hiding
/// module's surface, operators and their fixity included, still comes in.
#[test]
fn a_hiding_import_resolves_a_name_two_modules_export() {
    let dir = hiding_project(
        common::cinch_corpus::source("modules", "a_hiding_import_resolves_a_name_two_modules_export"),
    );
    let code = run_entry(&dir, "Main.cinch").expect("hiding run");
    assert_eq!(code, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A hidden name is out of scope under the module's qualifier as well,
/// not only bare.
#[test]
fn a_hidden_name_is_not_reachable_through_the_qualifier() {
    let dir = hiding_project(
        common::cinch_corpus::source("modules", "a_hidden_name_is_not_reachable_through_the_qualifier"),
    );
    let err = check_entry(&dir, "Main.cinch").expect_err("the hidden name is used");
    assert!(err.contains("shared"), "the refusal does not name the hidden name: {err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A hidden operator takes its fixity with it. `A` declares `<+>`
/// `infixl 5` and `C` declares its own `infixr 5`; with `A`'s hidden, an
/// unparenthesized chain parses by `C`'s declaration whichever import
/// comes first: `10 <+> 3 <+> 2` is `10 - (3 - 2)`.
#[test]
fn a_hidden_operator_does_not_bring_its_fixity() {
    let c = ("C.cinch", common::cinch_corpus::source("modules", "a_hidden_operator_does_not_bring_its_fixity"));
    for main in [
        common::cinch_corpus::source("modules", "a_hidden_operator_does_not_bring_its_fixity_2"),
        common::cinch_corpus::source("modules", "a_hidden_operator_does_not_bring_its_fixity_3"),
    ] {
        let dir = write_project(&[hiding_sources()[0], c, ("Main.cinch", main)]);
        let code = run_entry(&dir, "Main.cinch").expect("hidden operator run");
        assert_eq!(code, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Hiding a name the module does not export would silently hide nothing,
/// so it is refused, and so is hiding beside a selection.
#[test]
fn a_hiding_import_names_only_members_and_excludes_a_selection() {
    let dir = hiding_project(
        common::cinch_corpus::source("modules", "a_hiding_import_names_only_members_and_excludes_a_selection"),
    );
    let err = check_entry(&dir, "Main.cinch").expect_err("no such member");
    assert!(err.contains("`A` has no member `missing` to hide"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);

    let dir = hiding_project(
        common::cinch_corpus::source("modules", "a_hiding_import_names_only_members_and_excludes_a_selection_2"),
    );
    let err = check_entry(&dir, "Main.cinch").expect_err("hiding and selecting");
    assert!(err.contains("either selects members or hides them"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The collision refusal names both ways out.
#[test]
fn an_import_collision_suggests_renaming_or_hiding() {
    let dir = hiding_project(
        common::cinch_corpus::source("modules", "an_import_collision_suggests_renaming_or_hiding"),
    );
    let err = check_entry(&dir, "Main.cinch").expect_err("collision");
    assert!(err.contains("the name `shared` is imported from both A and B"), "{err}");
    assert!(err.contains("import B hiding (shared)"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
