//! Class instances over higher-kinded-data rows, whose methods read fields
//! of type family types: each dictionary built at a concrete instantiation
//! runs methods specialized to that instantiation's layout
//! (design/layouts-and-codegen.md, "Type-family-typed fields"), and code
//! whose instantiation no use can fix is refused.

mod common;

use std::process::Command;

/// `Col ctx n a` is a raw word or a counted block at `ResultCtx` (`I32`,
/// `String`) and a column reference block at `ExprCtx s`.
fn row_module_src() -> &'static str {
    common::cinch_corpus::source("family_layout_instances", "row_module")
}

/// A class with an instance over `Account ctx`, in a module of its own, so
/// the instance is checked before the code that builds its dictionaries.
fn label_module_src() -> &'static str {
    common::cinch_corpus::source("family_layout_instances", "label_module")
}

fn run_cinch(tag: &str, main_src: &str) {
    let dir = common::project(tag, &[("Row.cinch", row_module_src()), ("Labels.cinch", label_module_src()), ("Main.cinch", main_src)]);
    let exe = common::build(&dir, "Main.cinch", "program").expect("build program");
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "tag={tag}\nstdout:\n{}\nstderr:\n{stderr}\ndir: {}",
        String::from_utf8_lossy(&out.stdout),
        dir.display()
    );
    assert!(stderr.contains("leaked=0"), "tag={tag}: blocks leaked\nstderr:\n{stderr}");
    common::cleanup(&dir);
}

fn expect_build_error(tag: &str, main_src: &str, expected: &[&str]) {
    let dir = common::project(tag, &[("Row.cinch", row_module_src()), ("Labels.cinch", label_module_src()), ("Main.cinch", main_src)]);
    let res = common::build(&dir, "Main.cinch", "program");
    common::cleanup(&dir);
    let err = match res {
        Ok(exe) => panic!("tag={tag}: expected a compile error, but the build produced {}", exe.display()),
        Err(e) => e,
    };
    for sub in expected {
        assert!(err.contains(sub), "tag={tag}: expected an error containing `{sub}`, got:\n{err}");
    }
}

/// Instances whose methods read `Col ctx ...` fields at the instance's own
/// parameter, used at `Account ResultCtx` (a raw `I32` id) and at
/// `Account (ExprCtx Unit)` (a counted column reference): directly, through
/// class-polymorphic functions that take the dictionary as a value, through
/// a method that reaches its own instance's dictionary (`/=` calls `==`),
/// from a function generic over the context whose copies build the
/// dictionary at each caller's context, and from an instance in another
/// module. Every value drops without leaks.
#[test]
fn instance_methods_over_family_typed_fields_run_at_each_instantiation() {
    run_cinch(
        "fl_instances",
        common::cinch_corpus::source("family_layout_instances", "instance_methods_over_family_typed_fields_run_at_each_instantiation"),
    );
}

/// A method generic over the family's index through its own type
/// parameter: the dictionary is built once for every call of the method,
/// so no instantiation fixes the field's layout. The instance is refused,
/// naming the method, the field and the family, and saying how to make the
/// index concrete.
#[test]
fn a_method_generic_over_the_family_index_is_refused() {
    expect_build_error(
        "fl_method_own",
        common::cinch_corpus::source("family_layout_instances", "a_method_generic_over_the_family_index_is_refused"),
        &[
            "E-FAMILY-LAYOUT",
            "method `Main.Reader_Unit.read-id`",
            "field `id`",
            common::cinch_corpus::source("family_layout_instances", "a_method_generic_over_the_family_index_is_refused_2"),
            "Make the family's index a type parameter of the instance",
        ],
    );
}

/// A rank-n argument over the family's index: each call of the argument
/// chooses the index anew, so its code cannot be specialized to one
/// layout. Refused rather than run with the field read as a counted value
/// (which a raw `I32` id is not).
#[test]
fn a_rank_n_argument_over_the_family_index_is_refused() {
    expect_build_error(
        "fl_rank_n",
        common::cinch_corpus::source("family_layout_instances", "a_rank_n_argument_over_the_family_index_is_refused"),
        &[
            "E-FAMILY-LAYOUT",
            common::cinch_corpus::source("family_layout_instances", "a_rank_n_argument_over_the_family_index_is_refused_2"),
            "rank-n argument",
            "Take the family's index as an ordinary type parameter",
        ],
    );
}

/// A package defining an HKD row, a class with an instance over it, a
/// family-layout dependent function and an effect-polymorphic one.
fn rows_package_src() -> &'static str {
    common::cinch_corpus::source("family_layout_instances", "rows_package")
}

/// A program over the package: the package's instance at two contexts, its
/// own instance over the package's row, the package's dependent function,
/// and its effect-polymorphic one.
fn rows_program_src() -> &'static str {
    common::cinch_corpus::source("family_layout_instances", "rows_program")
}

/// Build the program against the package built as a package object, with
/// `extra` flags, and run it.
fn run_against_package_object(tag: &str, extra: &[&str]) {
    let dir = tempfile::tempdir().expect("project dir");
    let files = [
        ("package.toml", "schema = 2\nname = \"demo/app\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"main.cinch\" },\n]\n"),
        ("main.cinch", rows_program_src()),
        ("vendor/acme/rows/0.1.0/package.toml", "schema = 2\nname = \"acme/rows\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"data/rows.cinch\" },\n]\n"),
        ("vendor/acme/rows/0.1.0/data/rows.cinch", rows_package_src()),
    ];
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let package = dir.path().join("vendor/acme/rows/0.1.0");
    let object = package.join("rows.o");
    let mut options = cinch::driver::DriverOptions::default();
    options.emit_modules = vec!["data/rows".to_string()];
    let code = cinch::driver::driver_with_profile_opts(
        cinch::driver::Mode::EmitObject,
        cinch::driver::StageMode::Refresh,
        &package.join("data/rows.cinch"),
        Some(&object),
        &cinch::core::TargetProfile::native(),
        &options,
    )
    .expect("build the package object");
    assert_eq!(code, 0);
    let caches = tempfile::tempdir().expect("cache dir");
    let cpk = package.join("build/package.cpk");
    if extra.contains(&"--dependency-checking") {
        std::fs::remove_file(package.join("data/rows.cinch")).unwrap();
    }
    let mut args: Vec<&str> = vec!["build", "main.cinch", "-o", "bin", "--package-object", object.to_str().unwrap()];
    for flag in extra {
        args.push(if *flag == "<cpk>" { cpk.to_str().unwrap() } else { flag });
    }
    let build = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(dir.path())
        .args(&args)
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_SHARED_CACHE", caches.path().join("shared"))
        .env("CINCH_STORE", caches.path().join("store"))
        .output()
        .expect("run cinch");
    assert_eq!(build.status.code(), Some(0), "{tag}: build failed:\n{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(dir.path().join("bin")).env("CINCH_LEAK_CHECK", "1").output().expect("run the program");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "{tag}: program failed\n{stderr}");
    assert!(stderr.contains("leaked=0"), "{tag}: blocks leaked\n{stderr}");
}

/// Copies specialized for this program, of the package's instance, of its
/// dependent and effect-polymorphic functions, and of the program's own
/// instance over the package's row, are the program's units: the package
/// object was built before the program existed and cannot hold them.
#[test]
fn specialized_copies_of_a_package_s_code_link_into_the_program() {
    run_against_package_object("package object", &[]);
    run_against_package_object("interface optimisations", &["--interface-optimisations", "<cpk>"]);
}

#[test]
fn specialized_copies_from_checked_templates_link_without_source() {
    for scope in ["whole", "module", "local"] {
        run_against_package_object(scope, &["--dependency-checking", "interface", "--lowering-scope", scope]);
    }
}
