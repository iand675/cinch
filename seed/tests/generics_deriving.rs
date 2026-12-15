//! `deriving (...)` and `#[derive(...)]` with the built-in derivers
//! (`Generic`, `Eq`, `Show`, `ToJSON`, `FromJSON`), flat `data/generic`
//! (`DatatypeInfo`), and a custom deriver written as a `meta rule` over
//! the reflection queries of `meta/derive`: integration tests.
//! Routed through `common::run_executable`, `common::build_executable`,
//! and `common::check_diagnostics` so every test runs identically on both
//! the Rust seed and the self-hosted Stage 3 compiler. The base modules a
//! program imports (or a deriver's declarations import) load on demand
//! from the toolchain's base, so a project holds only its own sources.

mod common;

use cinch::driver::Package;
use std::path::PathBuf;
use std::process::Command;

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn write_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_generics_deriving_{}_{}_{}",
        name,
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for (fname, src) in files {
        let path = dir.join(fname);
        let parent = path.parent().expect("a project file has a directory");
        std::fs::create_dir_all(parent).unwrap_or_else(|e| panic!("mkdir for {fname}: {e}"));
        std::fs::write(&path, src).unwrap_or_else(|e| panic!("write {fname}: {e}"));
    }
    dir
}

fn run_code(name: &str, files: &[(&str, &str)]) -> i32 {
    let dir = write_project(name, files);
    let code = common::run_executable(&dir, "main.cinch")
        .unwrap_or_else(|e| panic!("{name}: compilation/run failed: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    code
}

fn run_ok(name: &str, files: &[(&str, &str)]) {
    assert_eq!(run_code(name, files), 0, "{name}: expected exit 0");
}

#[test]
fn stdlib_manifest_registers_generic_and_aeson_modules() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for name in [
        "data/generic",
        "data/scientific",
        "text/json/types",
        "text/json/generic",
        "text/json/aeson",
    ] {
        pkg.modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
    }
}

/// The built-in `Show` and `Eq` derivers on an enumeration, a record and a
/// parameterised type: the program compares what `show` returns and what
/// `==` answers, so a missing or wrong instance fails the exit code. The
/// `Show` deriver's declarations import `text/show` under an alias the
/// module never wrote; their instance resolves through that import.
#[test]
fn derived_show_and_eq_run_on_enum_record_and_parameterised_types() {
    let main = common::cinch_corpus::source("generics_deriving", "derived_show_and_eq_run_on_enum_record_and_parameterised_types");
    assert_eq!(run_code("derived_show_and_eq", &[("main.cinch", main)]), 42);
}

/// A deriver whose declarations import a base module the program never
/// names loads that module: `deriving (Generic)` needs `data/generic`
/// although the module imports nothing.
#[test]
fn a_derivers_import_loads_a_base_module_the_program_does_not_import() {
    let main = common::cinch_corpus::source("generics_deriving", "a_derivers_import_loads_a_base_module_the_program_does_not_import");
    run_ok("deriver_loads_base_module", &[("main.cinch", main)]);
}

#[test]
fn deriving_positions_and_attribute_forms() {
    let main = common::cinch_corpus::source("generics_deriving", "deriving_positions_and_attribute_forms");
    run_ok("deriving_positions_and_attribute_forms", &[("main.cinch", main)]);
}

#[test]
fn flat_deriving_wide_40_fields_and_24_ctors_plus_shapes() {
    let mut fields = Vec::with_capacity(40);
    let mut init_a = Vec::with_capacity(40);
    let mut init_b = Vec::with_capacity(40);
    for i in 1..=40 {
        fields.push(format!("f{i:02}: Int"));
        init_a.push(format!("f{i:02} = {i}"));
        init_b.push(format!("f{i:02} = {}", if i == 40 { 999 } else { i }));
    }
    let (fields, init_a, init_b) = (fields.join(", "), init_a.join(", "), init_b.join(", "));

    let mut sum_ctors = String::new();
    for i in 1..=24 {
        sum_ctors.push_str(&match i % 3 {
            0 => format!("  | S{i:02}: WideSum24\n"),
            1 => format!("  | S{i:02}: Int -> WideSum24\n"),
            _ => format!("  | S{i:02}: Int -> String -> WideSum24\n"),
        });
    }

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("generics_deriving", "flat_deriving_wide_40_fields_and_24_ctors_plus_shapes"), &[("fields", &(fields).to_string()), ("sum_ctors", &(sum_ctors).to_string()), ("init_a", &(init_a).to_string()), ("init_b", &(init_b).to_string())]);
    let dir = write_project("flat_wide_40_and_24", &[("main.cinch", &main)]);
    let exe = common::build_executable(&dir, "main.cinch", "flat_wide_exe")
        .unwrap_or_else(|e| panic!("flat_wide_40_and_24 build failed: {e}"));
    let output = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run flat_wide_exe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "flat_wide_40_and_24 exited {:?}, stderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "expected leaked=0 in stderr, got:\n{stderr}"
    );
}

/// A derived instance over a higher-kinded-data row constrains the field
/// types its parameter occurs in under a type family (`Eq (Col ctx
/// Required I32)`), not the parameter (`Eq ctx` has no instance at either
/// context), so `Eq` and `Show` work at `ResultCtx` (plain values) and at
/// `ExprCtx Unit` (column references); a row holding such rows takes their
/// constraints with its own parameter, through `List`'s instance.
#[test]
fn derived_instances_over_a_family_typed_row_work_at_each_context() {
    let row = common::cinch_corpus::source("generics_deriving", "derived_instances_over_a_family_typed_row_work_at_each_context");
    let main = common::cinch_corpus::source("generics_deriving", "derived_instances_over_a_family_typed_row_work_at_each_context_2");
    run_ok("hkd_row_deriving", &[("Row.cinch", row), ("main.cinch", main)]);
}

/// A derived `Generic` instance records the module that declares the
/// type by its full slash path: `parent` for a file's implicit root
/// module, `parent/child` for a module nested inside it.
#[test]
fn generic_metadata_names_a_root_module_and_a_nested_child_by_full_path() {
    let parent = common::cinch_corpus::source("generics_deriving", "generic_metadata_names_a_root_module_and_a_nested_child_by_full_path");
    let main = common::cinch_corpus::source("generics_deriving", "generic_metadata_names_a_root_module_and_a_nested_child_by_full_path_2");
    run_ok(
        "generic_module_paths",
        &[("parent.cinch", parent), ("main.cinch", main)],
    );
}

/// Instances derived in one module serve another: `Generic` records the
/// defining module, and `Eq` and `Show` answer for the imported types.
#[test]
fn cross_module_deriving_works_cleanly() {
    let models = common::cinch_corpus::source("generics_deriving", "cross_module_deriving_works_cleanly");
    let main = common::cinch_corpus::source("generics_deriving", "cross_module_deriving_works_cleanly_2");
    run_ok(
        "cross_module_deriving",
        &[("Models.cinch", models), ("main.cinch", main)],
    );
}

/// The JSON derivers across modules, with `#[json(...)]` options.
#[test]
fn cross_module_json_deriving_round_trips() {
    let models = common::cinch_corpus::source("generics_deriving", "cross_module_json_deriving_round_trips");
    let main = common::cinch_corpus::source("generics_deriving", "cross_module_json_deriving_round_trips_2");
    run_ok(
        "cross_module_json_deriving",
        &[("Models.cinch", models), ("main.cinch", main)],
    );
}

/// A custom deriver written as a `meta rule` over `meta/derive`: it reifies
/// a type's shape (kind, module, constructors, each field and its type, the
/// context `derived-constraints` computes) and emits an instance that
/// records it, and a second rule generates a value from the same reflected
/// fields. The program runs every generated declaration; `Pair Bool` has no
/// instance because the derived context asks `Describe a`.
#[test]
fn custom_deriver_reifies_a_types_shape_into_running_instances() {
    let main = common::cinch_corpus::source("generics_deriving", "custom_deriver_reifies_a_types_shape_into_running_instances");
    run_ok("custom_deriver_reifies_shape", &[("main.cinch", main)]);

    let without_instance = main.replace("describe (Pair 1 2)", "describe (Pair True True)");
    let dir = write_project("custom_deriver_context", &[("main.cinch", &without_instance)]);
    let diags = common::check_diagnostics(&dir, "main.cinch");
    let _ = std::fs::remove_dir_all(&dir);
    let err = diags.expect_err("Pair Bool has no Describe instance");
    assert!(err.contains("no instance for Describe Bool"), "{err}");
}

/// Each refusal names what the deriver cannot do, not a parse error.
#[test]
fn deriving_negative_diagnostics() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "gadt_rejected",
            common::cinch_corpus::source("generics_deriving", "deriving_negative_diagnostics"),
            "must return Expr applied to its parameters",
        ),
        (
            "erased_record_field_rejected",
            common::cinch_corpus::source("generics_deriving", "deriving_negative_diagnostics_2"),
            "cannot derive for record `WithErased` with erased field `proof`",
        ),
        (
            "erased_record_field_rejected_by_show",
            common::cinch_corpus::source("generics_deriving", "deriving_negative_diagnostics_3"),
            "cannot derive for record `WithErased` with erased field `proof`",
        ),
        (
            "derive_attr_on_function_rejected",
            common::cinch_corpus::source("generics_deriving", "deriving_negative_diagnostics_4"),
            "`#[derive(...)]` attaches to a `data` or `record` declaration",
        ),
        (
            "signature_without_deriver_rejected",
            common::cinch_corpus::source("generics_deriving", "deriving_negative_diagnostics_5"),
            "E-META-UNHANDLED-DERIVE",
        ),
    ];

    for (name, src, expected) in cases {
        let dir = write_project(name, &[("main.cinch", src)]);
        let diags = common::check_diagnostics(&dir, "main.cinch");
        let _ = std::fs::remove_dir_all(&dir);
        let err = diags.expect_err(&format!("{name}: expected a compile-time error"));
        assert!(err.contains(expected), "{name}: expected `{expected}` in:\n{err}");
    }
}

/// `#[json(...)]` is checked where it is attached: a type's options and a
/// field's, each refusal naming the option or the position.
#[test]
fn json_attr_negative_diagnostics() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "json_attr_on_function_rejected",
            common::cinch_corpus::source("generics_deriving", "json_attr_negative_diagnostics"),
            "`#[json(...)]` attaches to a `data` or `record` declaration or to a record field",
        ),
        (
            "json_attr_unknown_option_rejected",
            common::cinch_corpus::source("generics_deriving", "json_attr_negative_diagnostics_2"),
            "unknown option `bogus_option` in `#[json(...)]`",
        ),
        (
            "json_attr_invalid_sum_mode_rejected",
            common::cinch_corpus::source("generics_deriving", "json_attr_negative_diagnostics_3"),
            "unknown `sum` mode `not_a_mode` in `#[json(...)]`",
        ),
        (
            "json_field_option_rejected",
            common::cinch_corpus::source("generics_deriving", "json_attr_negative_diagnostics_4"),
            "unknown field option `rename = \"x\"` in `#[json(...)]` (a record field takes `flatten`)",
        ),
        (
            "json_flatten_on_type_rejected",
            common::cinch_corpus::source("generics_deriving", "json_attr_negative_diagnostics_5"),
            "unknown option `flatten` in `#[json(...)]`",
        ),
    ];

    for (name, src, expected) in cases {
        let dir = write_project(name, &[("main.cinch", src)]);
        let diags = common::check_diagnostics(&dir, "main.cinch");
        let _ = std::fs::remove_dir_all(&dir);
        let err = diags.expect_err(&format!("{name}: expected a compile-time error"));
        assert!(err.contains(expected), "{name}: expected `{expected}` in:\n{err}");
    }
}
