//! The base library artifact: the `cinch/base` package (`packages/stdlib`)
//! built once into the ordinary package-object form, the same form
//! `cinch pkg install` produces for any dependency (`pkg::materialize`):
//!
//! - `base.o`, the native object defining every base unit the package
//!   exports, assembled at the library optimisation level;
//! - `build/package.cpk`, the CINCHPK1 interface package: one checked
//!   interface per base module, the package execution metadata (module
//!   list, unit ABI, object content hash, runtime ABI) and the
//!   interface optimisation templates consumers specialise from;
//! - `base.ll`, the LLVM the object was assembled from.
//!
//! The artifact is addressed by content: a SHA-256 over the base's bytes
//! (the manifest and every module source the facade reaches, with their
//! paths), the compiler's source identity, the target profile and every `CINCH_*`
//! variable that can change what the build produces. An edited base, a
//! rebuilt compiler or another target therefore names another artifact,
//! and a lookup never serves one built from other inputs. A miss builds
//! the artifact (`ensure`).
//!
//! Artifacts live in the `base-artifact` bucket of the shared cache
//! (`CINCH_SHARED_CACHE`, default `~/.cache/cinch-bootstrap`), where
//! `tooling/bootstrap.sh cache status|gc` account for them. A build
//! writes into a private directory beside its entry and renames it into
//! place, so a reader sees a whole artifact or none; two processes racing
//! on one key each build, the first rename wins and the loser discards its
//! own copy. A published artifact carries a record (`published`) of the
//! files it was verified with; a lookup compares their lengths and
//! modification times against it and verifies the artifact in full only
//! when they differ. When the shared cache is switched off, the artifact is
//! built into a scratch directory for this process alone.
//!
//! The entry module is the one the Stage 3 library provider roots its base
//! artifact with (`tools/cinch-bootstrap/src/bootstrap_objects.rs`,
//! `ARTIFACT_ENTRY`), so both compilers describe the base the same way.

use crate::driver::{DriverOptions, Mode};
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;

/// The bucket under the shared cache root.
pub const BUCKET: &str = "base-artifact";

/// Version of the artifact's directory layout, in the key.
const ARTIFACT_FORMAT: u32 = 1;

/// The synthetic root the base object is built from: one module, named
/// by its file, with one closed unit. The Stage 3 provider's
/// `ARTIFACT_ENTRY` roots its base artifact with the same module and
/// unit, spelled in Draft 0.2.
pub const ENTRY_MODULE: &str = "CinchBaseObject";
pub const ENTRY_SOURCE: &str = concat!(
    "-- | Retain one closed executable artifact root.\n",
    "marker: Unit -> Unit\n",
    "marker unit = unit\n",
);

/// `CINCH_*` variables that cannot change the artifact, so the key leaves
/// them out. Every other `CINCH_*` variable is part of the key: one this
/// list does not name costs a separate artifact, never a wrong one.
///
/// - `CINCH_SHARED_CACHE`, `CINCH_DEBUG_BASE_ARTIFACT`,
///   `CINCH_BASE_ARTIFACT`: cache locations, switches and logs.
/// - `CINCH_BASE`, `CINCH_STDLIB`: where the base is found; its bytes are
///   hashed instead, so two copies of one base share an artifact.
/// - `CINCH_TRACE_DRIVER_PHASES`, `CINCH_MEM_PROFILE`,
///   `CINCH_DEBUG_QUERY_CACHE`, `CINCH_NO_QUERY_CACHE`: progress reports
///   and the consumer's own build output cache.
/// - `CINCH_HEAP_LIMIT`, `CINCH_CXX`, `CINCH_WASM_LD`, `CINCH_NODE`,
///   `CINCH_RUNTIME_ARCHIVE`: linking and running a consumer, after the
///   object exists.
/// - `CINCH_REGISTRY`, `CINCH_REGISTRY_TOKEN`: fetching packages; the base
///   comes from disk.
///
/// `CINCH_CLANG` stays in the key: it assembles the object.
pub(crate) const KEY_FREE_VARIABLES: &[&str] = &[
    "CINCH_SHARED_CACHE",
    "CINCH_DEBUG_BASE_ARTIFACT",
    "CINCH_BASE_ARTIFACT",
    "CINCH_BASE",
    "CINCH_STDLIB",
    "CINCH_TRACE_DRIVER_PHASES",
    "CINCH_MEM_PROFILE",
    "CINCH_DEBUG_QUERY_CACHE",
    "CINCH_NO_QUERY_CACHE",
    "CINCH_HEAP_LIMIT",
    "CINCH_CXX",
    "CINCH_WASM_LD",
    "CINCH_NODE",
    "CINCH_RUNTIME_ARCHIVE",
    "CINCH_REGISTRY",
    "CINCH_REGISTRY_TOKEN",
];

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn switched_off(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "" | "0" | "no" | "off" | "false" | "none"
    )
}

/// The shared cache root, resolved as `tooling/bootstrap.sh` resolves it:
/// `CINCH_SHARED_CACHE` (or `None` when it switches the cache off), then
/// `$XDG_CACHE_HOME/cinch-bootstrap`, then `~/.cache/cinch-bootstrap`.
pub fn shared_cache_root() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("CINCH_SHARED_CACHE") {
        if switched_off(&raw) {
            return None;
        }
        return Some(PathBuf::from(raw.trim()));
    }
    for (var, tail) in [("XDG_CACHE_HOME", "cinch-bootstrap"), ("HOME", ".cache/cinch-bootstrap")] {
        if let Ok(dir) = std::env::var(var) {
            if !dir.trim().is_empty() {
                return Some(PathBuf::from(dir.trim()).join(tail));
            }
        }
    }
    None
}

pub(crate) fn hex(h: Sha256) -> String {
    let mut out = String::with_capacity(64);
    for b in h.finalize() {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// The base's bytes: the manifest and every module source the facade
/// reaches, with their paths.
pub(crate) static BASE_DIGEST: LazyLock<String> = LazyLock::new(|| {
    if let Some(digest) = crate::driver::installed_base::fingerprint() {
        return digest.to_owned();
    }
    let mut h = Sha256::new();
    let manifest = crate::driver::base_package_manifest();
    h.update(b"manifest\0");
    h.update((manifest.len() as u64).to_le_bytes());
    h.update(manifest.as_bytes());
    for (path, source) in crate::driver::base_sources() {
        h.update(b"module\0");
        h.update((path.len() as u64).to_le_bytes());
        h.update(path.as_bytes());
        h.update((source.len() as u64).to_le_bytes());
        h.update(source.as_bytes());
    }
    hex(h)
});

/// The compiler's identity: the package version and its source build id
/// (`CINCH_BUILD_ID`, a hash of every Rust source the compiler is built
/// from), as the package store keys its entries (`store::package_key_for`),
/// plus whether this is a unit-test build or has debug assertions. Every
/// executable built from the same sources (the `cinch` binary and each
/// test binary linking the library) then shares one artifact, instead of
/// building its own.
pub(crate) static COMPILER_IDENTITY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "version={}\nbuild={}\ntest={}\ndebug_assertions={}\n",
        env!("CARGO_PKG_VERSION"),
        env!("CINCH_BUILD_ID"),
        cfg!(test),
        cfg!(debug_assertions),
    )
});

/// Every `CINCH_*` variable a key covers, sorted, as `NAME=value` lines.
pub(crate) fn keyed_environment(free: &[&str]) -> Vec<(String, String)> {
    let mut vars: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.to_string_lossy().into_owned())))
        .filter(|(k, _)| k.starts_with("CINCH_") && !free.contains(&k.as_str()))
        .collect();
    vars.sort();
    vars
}

/// The content key of the base artifact for `profile`.
pub fn key(profile: &crate::core::TargetProfile) -> String {
    let mut h = Sha256::new();
    let _ = write!(Hasher(&mut h), "format={ARTIFACT_FORMAT}\n");
    h.update(COMPILER_IDENTITY.as_bytes());
    h.update(b"base\0");
    h.update(BASE_DIGEST.as_bytes());
    let _ = write!(Hasher(&mut h), "\nprofile={profile:?}\n");
    for (k, v) in keyed_environment(KEY_FREE_VARIABLES) {
        h.update(b"env\0");
        h.update(k.as_bytes());
        h.update(b"=");
        h.update(v.as_bytes());
        h.update(b"\n");
    }
    hex(h)
}

struct Hasher<'a>(&'a mut Sha256);

impl std::fmt::Write for Hasher<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.update(s.as_bytes());
        Ok(())
    }
}

/// A built base artifact.
#[derive(Clone, Debug)]
pub struct BaseArtifact {
    /// The artifact directory.
    pub dir: PathBuf,
    /// `base.o`.
    pub object: PathBuf,
    /// The base modules the object defines, as its execution metadata
    /// names them.
    pub modules: Vec<String>,
}

impl BaseArtifact {
    /// The CINCHPK1 interface package (`build/package.cpk`).
    pub fn interfaces(&self) -> PathBuf {
        crate::driver::package_execution_path(&self.object)
    }

    /// The LLVM the object was assembled from.
    pub fn ir(&self) -> PathBuf {
        self.object.with_extension("ll")
    }

    /// Open the artifact in `dir`. An entry whose `published` record still
    /// names the object's and the interface package's length and
    /// modification time is the one that was verified when it was
    /// published (the content key names its inputs), so only those are
    /// compared. Otherwise the artifact is verified in full ([`verify`]):
    /// its execution metadata must match the object's bytes and the
    /// interfaces it packs, and its module list must be the loaded base's;
    /// a verified artifact gets a fresh record.
    pub fn open(dir: &Path) -> Result<BaseArtifact> {
        let object = dir.join("base.o");
        if let Some(modules) = published_modules(dir) {
            return Ok(BaseArtifact { dir: dir.to_path_buf(), object, modules });
        }
        let artifact = verify(dir)?;
        publish_record(&artifact)?;
        Ok(artifact)
    }
}

/// Verify the artifact in `dir` in full: `driver::verify_package_object`
/// checks the execution metadata against the object's bytes, the runtime
/// ABI and every packed interface, and the modules must be the loaded
/// base's.
pub fn verify(dir: &Path) -> Result<BaseArtifact> {
    let object = dir.join("base.o");
    let modules = crate::driver::verify_package_object(&object)?;
    let mut expected = base_module_names();
    expected.sort();
    let mut found = modules.clone();
    found.sort();
    if found != expected {
        return Err(Error::plain(format!(
            "{}: base artifact modules differ from the loaded base",
            dir.display()
        )));
    }
    Ok(BaseArtifact { dir: dir.to_path_buf(), object, modules })
}

/// The record of a verified artifact (`published`): its modules, and the
/// length and modification time of each file a lookup trusts. A lookup
/// refreshes the record's own modification time, which `cache gc` reads
/// as the artifact's last use.
pub const RECORD: &str = "published";

fn file_stamp(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some(format!("{} {modified}", meta.len()))
}

fn record_lines(artifact: &BaseArtifact) -> Option<String> {
    let mut text = format!(
        "object {}\ninterfaces {}\n",
        file_stamp(&artifact.object)?,
        file_stamp(&artifact.interfaces())?
    );
    for module in &artifact.modules {
        text.push_str("module ");
        text.push_str(module);
        text.push('\n');
    }
    Some(text)
}

fn publish_record(artifact: &BaseArtifact) -> Result<()> {
    let text = record_lines(artifact)
        .ok_or_else(|| Error::plain(format!("{}: unreadable artifact files", artifact.dir.display())))?;
    let tmp = artifact.dir.join(format!(
        "{RECORD}.{}.{}.tmp",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, artifact.dir.join(RECORD)))
        .map_err(|e| Error::plain(format!("{}: {e}", artifact.dir.display())))
}

/// The modules a still-valid `published` record names, or `None` when the
/// record is missing or any trusted file changed since it was written.
fn published_modules(dir: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(dir.join(RECORD)).ok()?;
    let mut lines = text.lines();
    let object = lines.next()?.strip_prefix("object ")?;
    let interfaces = lines.next()?.strip_prefix("interfaces ")?;
    if file_stamp(&dir.join("base.o"))? != object
        || file_stamp(&crate::driver::package_execution_path(&dir.join("base.o")))? != interfaces
    {
        return None;
    }
    let modules: Vec<String> = lines.map(|l| l.strip_prefix("module ").map(str::to_string)).collect::<Option<_>>()?;
    let mut sorted = modules.clone();
    sorted.sort();
    let mut expected = base_module_names();
    expected.sort();
    (sorted == expected).then_some(modules)
}

/// The loaded base's module names, in its dependency order.
pub fn base_module_names() -> Vec<String> {
    crate::driver::base_package().modules.iter().map(|m| m.name.clone()).collect()
}

fn note(message: &str) {
    if std::env::var_os("CINCH_DEBUG_BASE_ARTIFACT").is_some() {
        eprintln!("cinch: base artifact: {message}");
    }
}

/// Check an explicit installation before CLI commands that need the
/// prelude inventory but do not enter the ordinary project driver.
pub fn validate_selection() -> Result<()> {
    crate::driver::installed_base::is_installed().map(|_| ())
}

fn require_source_base() -> Result<()> {
    if crate::driver::installed_base::is_installed()? {
        return Err(Error::plain("building a base artifact requires a source package; set CINCH_BASE to the source directory"));
    }
    Ok(())
}

/// Build the base artifact for `profile` into `dir`, which must not exist.
pub fn build(dir: &Path, profile: &crate::core::TargetProfile) -> Result<BaseArtifact> {
    require_source_base()?;
    std::fs::create_dir_all(dir.parent().unwrap_or(Path::new(".")))
        .map_err(|e| Error::plain(format!("{}: {e}", dir.display())))?;
    std::fs::create_dir(dir).map_err(|e| Error::plain(format!("{}: {e}", dir.display())))?;
    let entry = dir.join(format!("{ENTRY_MODULE}.cinch"));
    std::fs::write(&entry, ENTRY_SOURCE)
        .map_err(|e| Error::plain(format!("{}: {e}", entry.display())))?;
    let object = dir.join("base.o");
    let options = DriverOptions {
        emit_modules: base_module_names(),
        dependency_checking: crate::driver::DependencyChecking::Source,
        ..DriverOptions::default()
    };
    crate::driver::driver_with_profile_opts(
        Mode::EmitObject,
        crate::driver::stage_mode_from_env(),
        &entry,
        Some(&object),
        profile,
        &options,
    )
    .map_err(|e| Error::plain(format!("build the base artifact: {e}")))?;
    BaseArtifact::open(dir)
}

/// The base artifact for `profile`, built on a miss.
pub fn ensure(profile: &crate::core::TargetProfile) -> Result<BaseArtifact> {
    require_source_base()?;
    let key = key(profile);
    let Some(root) = shared_cache_root() else {
        let dir = crate::driver::scratch_dir("base-artifact")?.join(&key);
        note(&format!("shared cache off; building {key} in {}", dir.display()));
        return build(&dir, profile);
    };
    let bucket = root.join(BUCKET);
    let dir = bucket.join(&key);
    if dir.is_dir() {
        match BaseArtifact::open(&dir) {
            Ok(artifact) => {
                note(&format!("hit {key}"));
                // Least recently used artifacts go first in `cache gc`.
                if let Ok(file) = std::fs::OpenOptions::new().write(true).open(dir.join(RECORD)) {
                    let _ = file.set_modified(std::time::SystemTime::now());
                }
                return Ok(artifact);
            }
            Err(e) => {
                note(&format!("entry {key} does not verify ({e}); rebuilding"));
                let stale = bucket.join(format!(
                    "{key}.{}.{}.stale.tmp",
                    std::process::id(),
                    TMP_SEQ.fetch_add(1, Ordering::Relaxed)
                ));
                if std::fs::rename(&dir, &stale).is_ok() {
                    let _ = std::fs::remove_dir_all(&stale);
                }
            }
        }
    } else {
        note(&format!("miss {key}"));
    }
    let tmp = bucket.join(format!(
        "{key}.{}.{}.tmp",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let built = build(&tmp, profile);
    if let Err(e) = built {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    match std::fs::rename(&tmp, &dir) {
        Ok(()) => note(&format!("stored {key}")),
        Err(_) if dir.is_dir() => {
            note(&format!("another build stored {key} first"));
            let _ = std::fs::remove_dir_all(&tmp);
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(Error::plain(format!("{}: {e}", dir.display())));
        }
    }
    BaseArtifact::open(&dir)
}

/// `cinch base-artifact [--out DIR]`: build (or find) the base artifact
/// for the host and print its directory. `--out` builds it into `DIR`,
/// which must not exist, outside the shared cache (a toolchain or Stage 3
/// provider that keeps its own copy).
pub fn cli(args: &[String]) -> i32 {
    const USAGE: &str = "usage: cinch base-artifact [--out DIR]";
    let out = match args {
        [] => None,
        [flag, dir] if flag == "--out" => Some(PathBuf::from(dir)),
        _ => {
            eprintln!("{USAGE}");
            return 2;
        }
    };
    let result = crate::driver::target_profile(&DriverOptions::default()).and_then(|profile| match &out {
        Some(dir) => build(dir, &profile),
        None => ensure(&profile),
    });
    match result {
        Ok(artifact) => {
            println!("{}", artifact.dir.display());
            0
        }
        Err(e) => {
            eprintln!("cinch base-artifact: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The artifact's interfaces are the ones a program check produces for
    /// the base today: every base module's checked interface and contract
    /// hash in `build/package.cpk` is the one the same compiler bundles
    /// into a program's own `build/Main.cpk` after checking the base from
    /// source in process.
    #[test]
    fn artifact_interfaces_are_the_in_process_base_check() {
        let profile = crate::core::TargetProfile::native();
        let tmp = tempfile::tempdir().expect("scratch");
        let artifact = build(&tmp.path().join("artifact"), &profile).expect("base artifact");
        let mut expected = base_module_names();
        expected.sort();
        let mut modules = artifact.modules.clone();
        modules.sort();
        assert_eq!(modules, expected, "the object covers every base module");

        let program = tmp.path().join("program");
        std::fs::create_dir(&program).expect("program dir");
        let main = program.join("Main.cinch");
        std::fs::write(&main, crate::cinch_corpus::source("src_base_artifact", "artifact_interfaces_are_the_in_process_base_check")).expect("program");
        let options = DriverOptions {
            no_query_cache: true,
            dependency_checking: crate::driver::DependencyChecking::Source,
            ..DriverOptions::default()
        };
        crate::driver::driver_with_profile_opts(
            Mode::EmitIr,
            crate::driver::stage_mode_from_env(),
            &main,
            Some(&program.join("Main.ll")),
            &profile,
            &options,
        )
        .expect("program check");
        let in_process: std::collections::HashMap<String, (crate::interface::Iface, String)> =
            crate::package_interfaces::read_interfaces(&program.join("build/Main.cpk"))
                .expect("program interfaces")
                .into_iter()
                .map(|(iface, hash)| (iface.module.clone(), (iface, hash)))
                .collect();
        let packed = crate::package_interfaces::read_interfaces(&artifact.interfaces())
            .expect("artifact interfaces");
        let mut compared = 0;
        for (iface, hash) in &packed {
            if iface.module == ENTRY_MODULE {
                continue;
            }
            let (checked, checked_hash) = in_process
                .get(&iface.module)
                .unwrap_or_else(|| panic!("{} is not a module of the in-process base check", iface.module));
            assert_eq!(hash, checked_hash, "contract hash of {}", iface.module);
            assert!(iface == checked, "interface of {} differs from the in-process check", iface.module);
            compared += 1;
        }
        assert_eq!(compared, expected.len(), "one artifact interface per base module");
    }
}
