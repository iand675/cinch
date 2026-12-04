//! The harness the bootstrap ladder's tests share: the project a rung is
//! exercised in, and the toolkit sources every project ships.
//!
//! The compiler does not embed the P30/P31 toolkit: `Text.Lex`,
//! `Text.Scan`, `Text.Parse`, `Text.Json` and `Text.Builder` are on disk and absent from
//! `seed/prelude/cinch-base.cinchpkg`, so a project ships them as
//! sources beside its entry. That is the rule
//! `design/stdlib-and-bootstrap.md` states and the pattern
//! `seed/tests/parsers.rs` and `json.rs` already use. Everything else
//! the bootstrap modules import (`Data.*`, `Text.Show`, `Text.Codec`,
//! `Effect.Io`/`Process`/`Fs`/`Clock`) is in the embedded family and
//! resolves on its own.

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{driver, DriverOptions, Mode};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub mod cpk;
pub mod external_frontend;
pub mod source_frontend;
pub mod kafka_broker;
mod release_seed;

/// Read the ABI recorded by the selected test frontend.
pub fn object_metadata(path: &Path) -> String {
    inspect_package(&path.with_extension("cpk"), "metadata", None)
}

/// Some native compiler fixtures mutate individual contracts or metadata rows.
/// Project the packed object into editable files for those tests only.
pub fn editable_object_fixture(path: &Path, contracts: &Path) -> String {
    inspect_package(&path.with_extension("cpk"), "editable", Some(contracts.as_os_str()))
}

pub fn interface_package_contract(path: &Path, module: &str) -> String {
    inspect_package(path, "module", Some(std::ffi::OsStr::new(module)))
}

fn inspect_package(path: &Path, projection: &str, argument: Option<&std::ffi::OsStr>) -> String {
    let bytes = std::fs::read(path)
        .unwrap_or_else(|e| panic!("read packed object {}: {e}", path.display()));
    let package = cpk::PackedInterfaces::open(&bytes)
        .unwrap_or_else(|e| panic!("open packed object {}: {e}", path.display()));
    let document = match projection {
        "module" => {
            let wanted = argument
                .expect("module name")
                .to_str()
                .expect("UTF-8 module name");
            let mut matched: Vec<_> = package
                .documents()
                .expect("decode packed documents")
                .into_iter()
                .filter(|(name, _, _)| name == wanted)
                .map(|(_, _, doc)| doc)
                .collect();
            assert_eq!(matched.len(), 1, "expected exactly one contract for {wanted}");
            matched.pop().unwrap()
        }
        "editable" => {
            let contracts = Path::new(argument.expect("contracts dir"));
            std::fs::create_dir_all(contracts).expect("create contracts dir");
            for (name, _, doc) in package.documents().expect("decode packed documents") {
                std::fs::write(contracts.join(format!("{name}.cinchif")), cpk::canonical(&doc))
                    .unwrap_or_else(|e| panic!("write {name}.cinchif: {e}"));
            }
            package.full_metadata().expect("decode full metadata")
        }
        _ => package.full_metadata().expect("decode full metadata"),
    };
    cpk::canonical(&document)
}

/// The toolkit a bootstrap project ships. Order follows the modules'
/// own imports: `Text.Parse` imports `Text.Lex` and `Text.Scan`; the
/// renderers emit through `Text.Builder`, because a right-nested
/// `string-concat` over a long sequence recopies its suffix at every step.
pub const TOOLKIT: &[(&str, &str)] = &[
    (
        "Text.Lex.cinch",
        include_str!("../../prelude/Text/Lex.cinch"),
    ),
    (
        "Text.Scan.cinch",
        include_str!("../../prelude/Text/Scan.cinch"),
    ),
    (
        "Text.Parse.cinch",
        include_str!("../../prelude/Text/Parse.cinch"),
    ),
    (
        "Text.Json.cinch",
        include_str!("../../prelude/Text/Json.cinch"),
    ),
    (
        "Text.Builder.cinch",
        include_str!("../../prelude/Text/Builder.cinch"),
    ),
    (
        "Data.Bytes.Word.cinch",
        include_str!("../../prelude/Data/Bytes/Word.cinch"),
    ),
    (
        "Text.Fnv.cinch",
        include_str!("../../prelude/Text/Fnv.cinch"),
    ),
];

/// A fresh project directory holding the toolkit and `files`. The caller
/// owns the directory's lifetime (`cleanup`), because a rung's evidence is
/// usually a file its program wrote there.
pub fn assert_source_root(compiled: &Path, active: &Path) {
    let compiled_root = compiled.canonicalize().expect("compiled package root");
    let active_root = active.canonicalize().expect("active package root");
    assert_eq!(compiled_root, active_root,
        "cached test paths refer to another checkout; use a separate Cargo target directory for this source snapshot");
}

fn project_directory(tag: &str) -> PathBuf {
    // A Cargo cache shared by copied checkouts can retain env! paths from
    // the previous checkout. Refuse that mixture before compiling a rung.
    let active_root = std::env::var_os("CINCH_TEST_SOURCE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().expect("active package root"));
    assert_source_root(Path::new(env!("CARGO_MANIFEST_DIR")), &active_root);
    prune_stale_projects();
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cinch_boot_{}_{}_{}", tag, std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");
    dir
}

/// Remove project directories a previous run left behind.
///
/// Every test that compiles a rung writes a whole compiler source tree into
/// the system temp directory, so one `cargo test` invocation for the ladder
/// leaves gigabytes behind and a full suite leaves hundreds of gigabytes.
/// A run shorter than the cutoff keeps its own directories, and every
/// sibling that outlives the cutoff is dead because no test run lasts that
/// long.
fn prune_stale_projects() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        const CUTOFF: std::time::Duration = std::time::Duration::from_secs(2 * 60 * 60);
        let root = std::env::temp_dir();
        let Ok(entries) = std::fs::read_dir(&root) else { return };
        let now = std::time::SystemTime::now();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !(name.starts_with("cinch_boot_") || name.starts_with("cinch-run-")) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_dir() {
                continue;
            }
            let stale = meta
                .modified()
                .ok()
                .and_then(|at| now.duration_since(at).ok())
                .is_some_and(|age| age > CUTOFF);
            if stale {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    });
}

fn host_module(directory: &Path) -> String {
    let host = TargetProfile::native();
    // Each fixture compiler owns a separate project and output directory.
    let epoch = cinch::interface::content_hash_bytes(directory.as_os_str().as_encoded_bytes());
    let mut source = String::from("module Cinch.Host where\n");
    for (name, value) in [
        ("host-triple", host.triple), ("host-os", host.os),
        ("host-arch", host.arch), ("host-libc", host.libc),
        ("compiler-epoch", epoch),
    ] {
        source.push_str(&format!("  {name} :: String\n  {name} = {value:?}\n"));
    }
    source
}

pub fn project(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    use std::collections::HashSet;
    let dir = project_directory(tag);
    for (name, src) in TOOLKIT.iter().chain(files.iter()) {
        std::fs::write(dir.join(name), src).unwrap_or_else(|e| panic!("write {name}: {e}"));
    }

    // Compiler fixtures select the source modules they exercise. Supply the
    // transitive imports of those modules (both compiler modules and any
    // non-base stdlib modules from `seed/prelude/`) from this checkout,
    // preserving every explicitly supplied source (including custom fixture versions).
    let base_modules: HashSet<String> = cinch::driver::base_package()
        .modules
        .iter()
        .map(|m| m.name.clone())
        .chain(std::iter::once("Prelude.Generated".to_string()))
        .collect();
    let mut provided = HashSet::new();
    let mut pending = Vec::new();
    for (name, source) in files {
        let is_compiler_fixture = name.starts_with("Cinch.") || source.contains("Cinch.");
        if let Ok(header) = cinch::driver::scan_file(source, name) {
            for (module, imports) in header.modules {
                pending.extend(imports.into_iter().map(|(dependency, _)| dependency).filter(|dep| {
                    if !is_compiler_fixture {
                        return false;
                    }
                    if module.starts_with("Cinch.") {
                        return true;
                    }
                    if matches!(dep.as_str(),
                        "Cinch.RuntimeAbi" | "Cinch.Index" | "Cinch.CoreBody" | "Cinch.Total")
                    {
                        return true;
                    }
                    !base_modules.contains(dep)
                }));
                provided.insert(module);
            }
        }
    }
    let bootstrap_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../compiler");
    let prelude_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    while let Some(module) = pending.pop() {
        if base_modules.contains(&module) || !provided.insert(module.clone()) {
            continue;
        }
        let name = format!("{module}.cinch");
        if dir.join(&name).exists() {
            continue;
        }
        let source = if module == "Cinch.Host" {
            host_module(&dir)
        } else if module == "Cinch.RuntimeAbi" {
            let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
            let lock_text = std::fs::read_to_string(repo_root.join("compiler/pins/library-provider.lock.json"))
                .expect("read library-provider.lock.json");
            let lock: serde_json::Value = serde_json::from_str(&lock_text).expect("parse library-provider.lock.json");
            let runtime_abi = lock["runtime_abi"]
                .as_i64()
                .expect("runtime_abi integer in library-provider.lock.json");
            let mut src = String::from_utf8(
                cinch_bootstrap::bootstrap::runtime_abi_source_for_root(&repo_root, runtime_abi)
                    .expect("generate Cinch.RuntimeAbi from actual runtime source"),
            )
            .expect("RuntimeABI UTF-8");
            src.push_str(&cinch_bootstrap::bootstrap::runtime_abi_manifest::cinch_selected_runtime_declarations(None, None));
            src
        } else if module.starts_with("Cinch.") {
            match std::fs::read_to_string(bootstrap_dir.join(&name)) {
                Ok(source) => source,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => panic!("read compiler fixture dependency {name}: {err}"),
            }
        } else {
            let rel = format!("{}.cinch", module.replace('.', "/"));
            match std::fs::read_to_string(prelude_dir.join(&rel)) {
                Ok(source) => source,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => panic!("read stdlib dependency {name}: {err}"),
            }
        };
        let header = cinch::driver::scan_file(&source, &name)
            .unwrap_or_else(|err| panic!("scan compiler fixture dependency {name}: {err}"));
        for (_, imports) in header.modules {
            pending.extend(imports.into_iter().map(|(dependency, _)| dependency));
        }
        std::fs::write(dir.join(&name), source).unwrap_or_else(|err| panic!("write {name}: {err}"));
    }
    dir
}

/// The driver call on a thread with a large stack: the checker recurses
/// over the elaborated program.
pub fn drive(mode: Mode, dir: &Path, entry: &str, out: Option<PathBuf>) -> Result<i32, String> {
    if let Some(compiler) = release_seed::configured()? {
        return release_seed::drive(&compiler, mode, StageMode::Refresh, dir, entry, out,
            &TargetProfile::native(), &DriverOptions::default());
    }
    if let Some(frontend) = external_frontend::configured()? {
        return external_frontend::drive(&frontend, mode, dir, entry, out);
    }
    drive_native(mode, dir, entry, out)
}

fn drive_native(mode: Mode, dir: &Path, entry: &str, out: Option<PathBuf>) -> Result<i32, String> {
    let path = dir.join(entry);
    on_driver_thread(move || driver(mode, &path, out.as_deref()))
}

fn on_driver_thread(compile: impl FnOnce() -> cinch::Result<i32> + Send + 'static) -> Result<i32, String> {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(compile)
        .expect("spawn driver thread")
        .join()
        .expect("driver thread panicked")
        .map_err(|e| e.to_string())
}

/// [`drive`] under an explicit compile-time I/O mode, for the native
/// target profile.
pub fn drive_with(mode: Mode, stage: StageMode, dir: &Path, entry: &str, out: Option<PathBuf>) -> Result<i32, String> {
    drive_with_profile(mode, stage, dir, entry, out, &TargetProfile::native())
}

/// [`drive`] under an explicit compile-time I/O mode and target profile.
/// The selected compiler receives the profile as flags, or the selector
/// names the profile fields it lacks.
pub fn drive_with_profile(mode: Mode, stage: StageMode, dir: &Path, entry: &str, out: Option<PathBuf>, profile: &TargetProfile) -> Result<i32, String> {
    drive_with_profile_opts(mode, stage, dir, entry, out, profile, &DriverOptions::default())
}

/// Drive the selected frontend with both a checked profile and linker options.
pub fn drive_with_profile_opts(mode: Mode, stage: StageMode, dir: &Path, entry: &str, out: Option<PathBuf>, profile: &TargetProfile, opts: &DriverOptions) -> Result<i32, String> {
    if let Some(compiler) = release_seed::configured()? {
        return release_seed::drive(&compiler, mode, stage, dir, entry, out, profile, opts);
    }
    if let Some(frontend) = external_frontend::configured()? {
        let request = external_frontend::profile_options_request(mode, stage, profile, opts)?;
        return external_frontend::drive_profile(&frontend, mode, dir, entry, out, &request);
    }
    let (path, profile, opts) = (dir.join(entry), profile.clone(), opts.clone());
    on_driver_thread(move || cinch::driver::driver_with_profile_opts(mode, stage, &path, out.as_deref(), &profile, &opts))
}

/// [`drive`] with explicit driver options (target triple, object roots,
/// program words). The selected compiler receives what it supports, or the
/// selector names the options it lacks.
pub fn drive_opts(mode: Mode, dir: &Path, entry: &str, out: Option<PathBuf>, opts: &DriverOptions) -> Result<i32, String> {
    if let Some(compiler) = release_seed::configured()? {
        let profile = cinch::driver::target_profile(opts).map_err(|error| error.to_string())?;
        return release_seed::drive(&compiler, mode, StageMode::Refresh, dir, entry, out, &profile, opts);
    }
    if let Some(frontend) = external_frontend::configured()? {
        let request = external_frontend::options_request(mode, opts)?;
        return external_frontend::drive_profile(&frontend, mode, dir, entry, out, &request);
    }
    drive_native_opts(mode, dir, entry, out, opts)
}

/// Exercise the Rust driver's target ABI and linker, independently of the selected frontend.
pub fn drive_native_opts(mode: Mode, dir: &Path, entry: &str, out: Option<PathBuf>, opts: &DriverOptions) -> Result<i32, String> {
    let (path, opts) = (dir.join(entry), opts.clone());
    on_driver_thread(move || cinch::driver::driver_opts(mode, &path, out.as_deref(), &opts))
}

/// Observe the native compiler's actual post-count view on the caller's compiler
/// stack. A Rust callback cannot be transported into a selected Source compiler;
/// its SourceExecutionContext/SourceEmission consumer is a separate acceptance gate.
#[allow(clippy::too_many_arguments)]
pub fn drive_native_proof_component(mode: Mode, stage: StageMode, dir: &Path,
    entry: &str, out: Option<PathBuf>, profile: &TargetProfile, opts: &DriverOptions,
    attachment: &mut dyn cinch::driver::ProductionProofAttachment) -> Result<i32, String> {
    if external_frontend::configured()?.is_some() {
        return Err("Rust post-count proof attachments are native components, not selected Source frontend proof consumers".into());
    }
    cinch::driver::driver_with_profile_opts_and_proof(mode, stage, &dir.join(entry),
        out.as_deref(), profile, opts, attachment).map_err(|error| error.to_string())
}

/// Compile and run `entry`; the exit code is the program's.
pub fn run(dir: &Path, entry: &str) -> i32 {
    match drive(Mode::Run, dir, entry, None) {
        Ok(code) => code,
        Err(e) => panic!("{entry}: compilation failed: {e}"),
    }
}

/// Run a project whose only observed output is the program's exit status.
pub fn run_executable(dir: &Path, entry: &str) -> Result<i32, String> {
    if let Some(compiler) = release_seed::configured()? {
        return release_seed::drive(&compiler, Mode::Run, StageMode::Refresh, dir, entry, None,
            &TargetProfile::native(), &DriverOptions::default());
    }
    match external_frontend::configured()? {
        Some(frontend) => {
            let mut request = external_frontend::Request::default();
            request.discard_interfaces = true;
            external_frontend::drive_profile(&frontend, Mode::Run, dir, entry, None, &request)
        }
        None => drive_native(Mode::Run, dir, entry, None),
    }
}

/// Type-check `entry` only.
pub fn check(dir: &Path, entry: &str) -> Result<(), String> {
    drive(Mode::Check, dir, entry, None).map(|_| ())
}

/// Check a project whose caller consumes only success or diagnostics.
pub fn check_diagnostics(dir: &Path, entry: &str) -> Result<(), String> {
    if let Some(compiler) = release_seed::configured()? {
        return release_seed::drive(&compiler, Mode::Check, StageMode::Refresh, dir, entry, None,
            &TargetProfile::native(), &DriverOptions::default()).map(|_| ());
    }
    match external_frontend::configured()? {
        Some(frontend) => external_frontend::check_diagnostics(&frontend, dir, entry),
        None => drive_native(Mode::Check, dir, entry, None).map(|_| ()),
    }
}

/// Like [`check_diagnostics`], but without automatic stdlib prelude resolution
/// on external frontends so tests can omit specific prelude modules on purpose.
pub fn check_diagnostics_no_prelude_discovery(dir: &Path, entry: &str) -> Result<(), String> {
    if let Some(compiler) = release_seed::configured()? {
        return release_seed::drive(&compiler, Mode::Check, StageMode::Refresh, dir, entry, None,
            &TargetProfile::native(), &DriverOptions::default()).map(|_| ());
    }
    match external_frontend::configured()? {
        Some(frontend) => external_frontend::check_diagnostics_no_prelude_discovery(&frontend, dir, entry),
        None => drive_native_opts(
            Mode::Check,
            dir,
            entry,
            None,
            &DriverOptions { no_stdlib_discovery: true, ..DriverOptions::default() },
        )
        .map(|_| ()),
    }
}

/// Read checked contracts from the compiler that checked the project.
pub fn check_interfaces(dir: &Path, entry: &str) -> Result<Vec<cinch::interface::Iface>, String> {
    check(dir, entry)?;
    project_interfaces(dir, entry)
}

/// [`check_interfaces`] under an explicit target profile.
pub fn check_interfaces_profile(dir: &Path, entry: &str, profile: &TargetProfile) -> Result<Vec<cinch::interface::Iface>, String> {
    drive_with_profile(Mode::Check, StageMode::Refresh, dir, entry, None, profile)?;
    project_interfaces(dir, entry)
}

/// Read the checked contracts the selected compiler wrote for this entry.
pub fn project_interfaces(dir: &Path, entry: &str) -> Result<Vec<cinch::interface::Iface>, String> {
    let name = Path::new(entry).file_stem().expect("fixture entry name");
    let mut path = dir.join("build").join(name);
    path.as_mut_os_string().push(".cpk");
    cinch::interface::read_package(&path)
        .map(|rows| rows.into_iter().map(|(iface, _)| iface).collect())
        .map_err(|error| error.to_string())
}

pub fn project_interface(dir: &Path, entry: &str, module: &str) -> cinch::interface::Iface {
    project_interfaces(dir, entry).expect("read checked project package")
        .into_iter().find(|iface| iface.module == module)
        .unwrap_or_else(|| panic!("missing checked interface for {module}"))
}

/// Produce editable Native contracts for tests that author manifests or
/// intentionally corrupt individual documents.
pub fn check_library_fixture_native(dir: &Path, entry: &str) -> Result<(), String> {
    drive_native(Mode::Check, dir, entry, None)?;
    let interfaces = project_interfaces(dir, entry)?;
    if interfaces.is_empty() { return Err("Native library fixture produced no checked interfaces".into()); }
    for iface in interfaces {
        let module = &iface.module;
        if module == "Cinch" || module.starts_with("Cinch.") {
            return Err(format!("Native library fixture contains compiler implementation module {module}"));
        }
        std::fs::write(dir.join("build").join(format!("{module}.cinchif")), iface.to_json())
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Runtime for host programs emitted by a compiler fixture in this test.
pub fn host_runtime_archive() -> PathBuf {
    if external_frontend::configured().expect("valid compiler selector").is_some() {
        let archive = std::env::var_os("CINCH_TEST_RUNTIME_ARCHIVE")
            .filter(|path| !path.is_empty())
            .expect("selected compiler fixture requires CINCH_TEST_RUNTIME_ARCHIVE");
        return PathBuf::from(archive);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime/target/release/libcinchruntime.a")
}

/// Build `entry` into an executable named `out` inside the project.
pub fn build(dir: &Path, entry: &str, out: &str) -> Result<PathBuf, String> {
    build_fixture(dir, entry, out, false)
}

/// Build a fixture whose tests only run the resulting program.
pub fn build_executable(dir: &Path, entry: &str, out: &str) -> Result<PathBuf, String> {
    build_fixture(dir, entry, out, true)
}

/// Build a runtime fixture under the requested profile without publishing unused interfaces.
pub fn build_executable_with_profile(dir: &Path, entry: &str, exe: &Path, profile: &TargetProfile) -> Result<i32, String> {
    if let Some(compiler) = release_seed::configured()? {
        return release_seed::drive(&compiler, Mode::Build, StageMode::Refresh, dir, entry,
            Some(exe.to_owned()), profile, &DriverOptions::default());
    }
    if let Some(frontend) = external_frontend::configured()? {
        let mut request = external_frontend::profile_request(Mode::Build, StageMode::Refresh, profile)?;
        request.discard_interfaces = true;
        return external_frontend::drive_profile(&frontend, Mode::Build, dir, entry, Some(exe.to_owned()), &request);
    }
    drive_with_profile(Mode::Build, StageMode::Refresh, dir, entry, Some(exe.to_owned()), profile)
}

fn build_fixture(dir: &Path, entry: &str, out: &str, executable_only: bool) -> Result<PathBuf, String> {
    let exe = dir.join(out);
    let code = if let Some(compiler) = release_seed::configured()? {
        release_seed::drive(&compiler, Mode::Build, StageMode::Refresh, dir, entry,
            Some(exe.clone()), &TargetProfile::native(), &DriverOptions::default())?
    } else { match external_frontend::configured()? {
        Some(frontend) => {
            let mut request = external_frontend::Request::default();
            request.discard_interfaces = executable_only;
            external_frontend::drive_profile(&frontend, Mode::Build, dir, entry, Some(exe.clone()), &request)?
        }
        None => drive_native(Mode::Build, dir, entry, Some(exe.clone()))?,
    }};
    if code != 0 { return Err(format!("building {entry} returned {code}")); }
    Ok(exe)
}

/// Reuse only an explicitly supplied, byte-identical Native-built Cinch
/// refinement-checker fixture. The final selected frontend always builds it.
pub fn build_refinement_checker(dir: &Path, out: &str) -> Result<PathBuf, String> {
    let Some(path) = std::env::var_os("CINCH_TEST_REFINEMENT_EMITTER") else { return build_executable(dir, "Main.cinch", out); };
    if external_frontend::configured()?.is_some() { return Err("a cached Native checker cannot replace the selected Cinch frontend".into()); }
    let path = PathBuf::from(path).canonicalize().map_err(|e| e.to_string())?;
    let sources = |root: &Path| -> Result<std::collections::BTreeMap<std::ffi::OsString, Vec<u8>>, String> {
        let mut files = std::collections::BTreeMap::new();
        for item in std::fs::read_dir(root).map_err(|e| e.to_string())? {
            let file = item.map_err(|e| e.to_string())?.path();
            // Runtime-fed source.cinch is written after fixture compilation.
            if file.is_file() && file.extension().is_some_and(|e| e == "cinch") && file.file_name().unwrap() != "source.cinch" {
                files.insert(file.file_name().unwrap().to_owned(), std::fs::read(file).map_err(|e| e.to_string())?);
            }
        }
        Ok(files)
    };
    let entry = std::fs::read(dir.join("Main.cinch")).map_err(|e| e.to_string())?;
    if entry.as_slice() != include_bytes!("../../../compiler/programs/Run.SourceRefinements.cinch").as_slice() {
        return Err("refinement fixture has another compiler entry".into());
    }
    if sources(dir)? != sources(path.parent().ok_or("cached checker has no source directory")?)? {
        return Err("cached refinement checker source inputs changed".into());
    }
    Ok(path)
}

/// A file the program wrote in its project, as text.
pub fn read_output(dir: &Path, name: &str) -> String {
    let path = dir.join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

pub fn cleanup(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

/// Assert that a library module and every declaration it contains carry
/// canonical (non-legacy) documentation, with no parser diagnostics or orphaned
/// comments, and that the documentation stands on its own without naming
/// another language's standard library.
#[allow(dead_code)]
pub fn assert_documented(name: &str, source: &str) {
    let parsed = cinch::cinchdoc::parse_source(source, Some(name), name, None, false).unwrap();
    assert!(parsed.doc.is_some(), "{name}: missing module documentation");
    assert!(parsed.diagnostics.is_empty(), "{name}: {:?}", parsed.diagnostics);
    assert!(parsed.orphans.is_empty(), "{name}: orphaned documentation");
    let mut declarations = Vec::new();
    cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
    for declaration in declarations {
        let doc = declaration.doc.as_ref().unwrap_or_else(|| panic!("{name}: {} has no documentation", declaration.id));
        assert!(!doc.legacy, "{name}: {} uses legacy documentation", declaration.id);
        let text = doc.markdown.to_lowercase();
        assert!(!text.contains("golang") && !text.contains("go's") && !text.contains(" go "), "{name}: {} names another standard library", declaration.id);
    }
}
