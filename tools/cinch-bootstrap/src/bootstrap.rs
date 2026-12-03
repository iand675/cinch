//! Build explicit compiler stages without letting a later stage call the seed
//! (1:1 port of tooling/bootstrap.py).
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::bootstrap_interfaces::{interface_hash, read_contract, validate_contract, verify_dependencies};
use crate::bootstrap_objects::{self, requested_roots};
use crate::build_slots;
use crate::json::{self, Json};
use crate::pack_interfaces::{self, PackedInterfaces};
use crate::pgo;
use crate::sha256;
use crate::shard_ir;
use crate::stdlib_closure;
use crate::sys::{self, flock_file, LOCK_EX, LOCK_NB, LOCK_SH};

#[path = "../../../seed/runtime/abi_source_manifest.rs"]
pub mod runtime_abi_manifest;

pub const TOOLKIT: &[&str] = &["Lex", "Scan", "Parse", "Json", "Builder", "StringBuilder"];
pub const COMPILER_PRELUDE: &[&str] = &["Data.Array", "Data.Bytes.Word", "Text.Fnv"];
pub const PROTOCOL: i64 = 4;
pub const RUNTIME_ABIS: &[i64] = &[5, 6, 7, 8, 9, 10];
pub const DEV_SHARDS: usize = 48;
pub const PGO_DEFAULT: bool = true;

pub const NATIVE_BUILD_SCRIPT: &str = "compiler/build.rs";
pub const NATIVE_GRAMMAR: &str = "tooling/tree-sitter-cinch";
pub const SEED_TREE: &str = "compiler";
pub const SEED_WORKING_TREE: &str = "seed";
pub const NATIVE_GRAMMAR_INPUTS: &[&str] = &["grammar.js", "tree-sitter.json", "src/scanner.c"];
pub const NATIVE_GRAMMAR_BINDINGS: &[&str] =
    &["Cargo.toml", "bindings/rust/build.rs", "bindings/rust/lib.rs"];
pub const PIN_KEYED: &[&str] = &["stage0", "seed-sources", "library-sources", "library-provider"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderInfo {
    pub runtime: PathBuf,
    pub object: PathBuf,
    pub configuration: Json,
    pub identity: Json,
    pub interface_package: PathBuf,
}

type RunHook = Arc<
    dyn Fn(&[String], &Path, &Path, bool, Option<&BTreeMap<String, String>>) -> Result<i32, String>
        + Send
        + Sync,
>;
type ProviderHook = Arc<dyn Fn() -> Result<ProviderInfo, String> + Send + Sync>;

#[derive(Clone)]
pub struct BootstrapContext {
    pub root: PathBuf,
    pub build: PathBuf,
    pub host: Json,
    pub library_artifact: Option<PathBuf>,
    pub jobs: usize,
    pub shards: usize,
    pub stable_shards: bool,
    pub pgo: bool,
    pub pgo_seed: bool,
    pub frozen_sources: Option<BTreeMap<String, Vec<u8>>>,
    pub link_shards: Arc<Mutex<LinkShardCache>>,
    // Optional hooks for unit testing
    pub run_hook: Option<RunHook>,
    pub provider_hook: Option<ProviderHook>,
    pub override_library_snapshot: Option<PathBuf>,
    pub override_library_lock: Option<Json>,
    pub override_seed_runtime: Option<PathBuf>,
    pub override_build_seed: Option<PathBuf>,
    pub override_seed_inputs: Option<(Json, Vec<u8>)>,
    pub override_seed_sources: Option<BTreeMap<String, Vec<u8>>>,
}

#[derive(Default)]
pub struct LinkShardCache {
    pub key: Option<(PathBuf, String, usize, bool)>,
    pub files: Vec<(PathBuf, String)>,
}

impl BootstrapContext {
    pub fn from_env() -> Self {
        let root = sys::find_repo_root();
        let build = match env::var("CINCH_BOOTSTRAP_BUILD") {
            Ok(val) if !val.is_empty() => sys::resolve_path(Path::new(&val)),
            _ => root.join("build/bootstrap"),
        };
        Self {
            root,
            build,
            host: sys::host_json(),
            library_artifact: None,
            jobs: 1,
            shards: 1,
            stable_shards: false,
            pgo: false,
            pgo_seed: false,
            frozen_sources: None,
            link_shards: Arc::new(Mutex::new(LinkShardCache::default())),
            run_hook: None,
            provider_hook: None,
            override_library_snapshot: None,
            override_library_lock: None,
            override_seed_runtime: None,
            override_build_seed: None,
            override_seed_inputs: None,
            override_seed_sources: None,
        }
    }

    pub fn pgo_dir(&self) -> PathBuf {
        self.build.join("pgo")
    }

    pub fn git_root(&self) -> PathBuf {
        let marker = self.root.join(".jj/repo");
        if marker.is_file() {
            if let Ok(raw) = fs::read_to_string(&marker) {
                let target = PathBuf::from(raw.trim());
                let resolved = if target.is_absolute() {
                    sys::resolve_path(&target)
                } else {
                    sys::resolve_path(&self.root.join(".jj").join(target))
                };
                if let Some(p1) = resolved.parent() {
                    if let Some(p2) = p1.parent() {
                        return p2.to_path_buf();
                    }
                }
            }
        }
        self.root.clone()
    }

    pub fn native_source_archive(&self, revision: &str) -> Result<Vec<u8>, String> {
        if let Ok(supplied) = env::var("CINCH_SOURCE_ARCHIVES") {
            if !supplied.is_empty() {
                let archive = Path::new(&supplied).join(format!("{revision}.tar"));
                if !archive.is_file() {
                    return Err(format!(
                        "CINCH_SOURCE_ARCHIVES has no archive for the pinned revision: {}",
                        archive.display()
                    ));
                }
                return fs::read(&archive).map_err(|e| format!("read {}: {e}", archive.display()));
            }
        }
        let where_dir = self.git_root();
        let has_seed = Command::new("git")
            .args(["ls-tree", "--name-only", revision, "--", SEED_WORKING_TREE])
            .current_dir(&where_dir)
            .output()
            .map_err(|e| format!("git ls-tree: {e}"))?;
        if !has_seed.status.success() {
            return Err("git ls-tree failed".into());
        }
        let tree = if !String::from_utf8_lossy(&has_seed.stdout).trim().is_empty() {
            SEED_WORKING_TREE
        } else {
            SEED_TREE
        };
        let mut paths = vec![tree.to_string()];
        let manifest = Command::new("git")
            .args(["show", &format!("{revision}:{tree}/Cargo.toml")])
            .current_dir(&where_dir).output()
            .map_err(|e| format!("git show native manifest: {e}"))?;
        if !manifest.status.success() { return Err("git show native manifest failed".into()); }
        if seed_uses_bootstrap_library(&manifest.stdout)? {
            paths.push("tools/cinch-bootstrap".into());
        }
        let build_script = Command::new("git")
            .args([
                "ls-tree",
                "--name-only",
                revision,
                "--",
                &format!("{tree}/build.rs"),
            ])
            .current_dir(&where_dir)
            .output()
            .map_err(|e| format!("git ls-tree build.rs: {e}"))?;
        if !build_script.status.success() {
            return Err("git ls-tree build.rs failed".into());
        }
        if !build_script.stdout.is_empty() {
            let manifest = format!("{NATIVE_GRAMMAR}/Cargo.toml");
            let has_binding = Command::new("git")
                .args(["ls-tree", "--name-only", revision, "--", &manifest])
                .current_dir(&where_dir)
                .output()
                .map_err(|e| format!("git ls-tree grammar: {e}"))?;
            for &part in NATIVE_GRAMMAR_INPUTS {
                paths.push(format!("{NATIVE_GRAMMAR}/{part}"));
            }
            if !has_binding.stdout.is_empty() {
                for &part in NATIVE_GRAMMAR_BINDINGS {
                    paths.push(format!("{NATIVE_GRAMMAR}/{part}"));
                }
            }
        }
        let out = Command::new("git")
            .arg("archive")
            .arg(revision)
            .args(&paths)
            .current_dir(&where_dir)
            .output()
            .map_err(|e| format!("git archive: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "git archive failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        Ok(out.stdout)
    }

    pub fn seed_sources(&self, directory: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
        if let Some(ref over) = self.override_seed_sources {
            return Ok(over.clone());
        }
        collect_seed_sources(directory)
    }

    pub fn run_cmd(
        &self,
        command: &[String],
        cwd: &Path,
        log: &Path,
        append: bool,
        env_extra: Option<&BTreeMap<String, String>>,
    ) -> Result<i32, String> {
        Ok(self.run_cmd_measured(command, cwd, log, append, env_extra)?.exit_code)
    }

    pub fn run_cmd_measured(
        &self,
        command: &[String],
        cwd: &Path,
        log: &Path,
        append: bool,
        env_extra: Option<&BTreeMap<String, String>>,
    ) -> Result<sys::ProcUsage, String> {
        if let Some(ref hook) = self.run_hook {
            let started = Instant::now();
            let code = hook(command, cwd, log, append, env_extra)?;
            return Ok(sys::ProcUsage {
                exit_code: code,
                wall_ms: started.elapsed().as_millis() as u64,
                ..Default::default()
            });
        }
        run_subprocess_measured(command, cwd, log, append, env_extra)
    }

    pub fn seed_inputs(&self) -> Result<(Json, Vec<u8>), String> {
        if let Some(ref over) = self.override_seed_inputs {
            return Ok(over.clone());
        }
        let lock = read_json(&self.root.join("compiler/pins/stage0.lock.json"));
        if lock.get_i64("schema") != Some(1) {
            return Err("unsupported or missing compiler/pins/stage0.lock.json".into());
        }
        let patch_rel = lock
            .get_str("patch")
            .ok_or("stage0 lock missing patch field")?;
        let patch = fs::read(self.root.join(patch_rel))
            .map_err(|e| format!("read {}: {e}", patch_rel))?;
        if Some(sha256::digest(&patch).as_str()) != lock.get_str("patch_sha256") {
            return Err(
                "the stage-0 patch differs from its lock; update the seed intentionally".into(),
            );
        }
        Ok((lock, patch))
    }

    pub fn library_provider_lock(&self) -> Result<Json, String> {
        if let Some(ref over) = self.override_library_lock {
            return Ok(over.clone());
        }
        let lock = read_json(&self.root.join("compiler/pins/library-provider.lock.json"));
        if !matches!(lock, Json::Object(_)) {
            return Err("unsupported or missing library producer lock".into());
        }
        let schema_ok = lock.get_i64("schema") == Some(1);
        let abi = lock.get_i64("runtime_abi");
        let abi_ok = abi.map_or(false, |a| RUNTIME_ABIS.contains(&a));
        let rev_ok = lock
            .get_str("revision")
            .map_or(false, |r| sys::is_hex_len(r, 40));
        let src_ok = lock
            .get_str("source_sha256")
            .map_or(false, |s| sys::is_hex_len(s, 64));
        if !schema_ok || !abi_ok || !rev_ok || !src_ok {
            return Err("unsupported or missing library producer lock".into());
        }
        let source_abi = self.root.join("compiler/Cinch.RuntimeAbi.cinch");
        let expected_abi_src = runtime_abi_source(abi.unwrap())?;
        if !source_abi.is_file() || fs::read(&source_abi).ok().as_deref() != Some(&expected_abi_src)
        {
            return Err(
                "library producer runtime ABI differs from the compiler's target ABI".into(),
            );
        }
        Ok(lock)
    }

    pub fn prebuilt_compiler(
        &self,
        revision: &str,
        source_sha256: Option<&str>,
    ) -> Result<Option<PathBuf>, String> {
        let supplied = env::var("CINCH_PREBUILT_COMPILERS").unwrap_or_default();
        if supplied.is_empty() {
            return Ok(None);
        }
        let root = PathBuf::from(supplied);
        let mut candidates = Vec::new();
        if let Some(sha) = source_sha256 {
            candidates.push(root.join(sha).join("cinch"));
        }
        candidates.push(root.join(revision).join("cinch"));
        for product in &candidates {
            if sys::is_executable(product) {
                return Ok(Some(product.clone()));
            }
        }
        Err(format!(
            "CINCH_PREBUILT_COMPILERS has no executable for the pinned compiler: {}",
            candidates[0].display()
        ))
    }

    pub fn build_seed(&self) -> Result<PathBuf, String> {
        if let Some(ref over) = self.override_build_seed {
            return Ok(over.clone());
        }
        let (lock, patch) = self.seed_inputs()?;
        let inputs = json::obj([
            ("protocol", Json::Int(PROTOCOL as i128)),
            ("host", self.host.clone()),
            ("seed", lock.clone()),
        ]);
        let directory = self.build.join("stage0");
        let snapshot_id = sha256::digest(lock.to_python_default().as_bytes());
        let snapshot = self.build.join("seed-sources").join(&snapshot_id);
        if !snapshot.exists() {
            let rev = lock.get_str("revision").ok_or("seed lock missing revision")?;
            let archive = self.native_source_archive(rev)?;
            let temporary = snapshot.with_file_name(format!("{snapshot_id}.preparing"));
            if temporary.exists() {
                let _ = fs::remove_dir_all(&temporary);
            }
            fs::create_dir_all(&temporary)
                .map_err(|e| format!("create {}: {e}", temporary.display()))?;
            crate::tar::extract_safe(&archive, &temporary)?;
            let mut child = Command::new("patch")
                .args(["--batch", "-p1"])
                .current_dir(&temporary)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("spawn patch: {e}"))?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(&patch);
            }
            let out = child
                .wait_with_output()
                .map_err(|e| format!("wait patch: {e}"))?;
            if !out.status.success() {
                let mut msg = out.stdout;
                msg.extend_from_slice(&out.stderr);
                return Err(format!(
                    "could not apply the pinned seed patch: {}",
                    String::from_utf8_lossy(&msg)
                ));
            }
            fs::rename(&temporary, &snapshot)
                .map_err(|e| format!("rename {} -> {}: {e}", temporary.display(), snapshot.display()))?;
        }
        let expected_sha = lock.get_str("source_sha256").unwrap_or("");
        if source_hash(&self.seed_sources(&snapshot)?) != expected_sha {
            return Err("the seed source snapshot differs from the pinned source hash".into());
        }
        if cached(&directory, &inputs) {
            println!("stage0: verified cached seed");
            return Ok(directory.join("cinch"));
        }
        fs::create_dir_all(&directory).map_err(|e| format!("create {}: {e}", directory.display()))?;
        let target = self.build.join("cargo").join(&snapshot_id);
        let log = directory.join("build.log");
        let rev = lock.get_str("revision").unwrap_or("");
        let stage_started = Instant::now();
        let mut steps = Vec::new();
        let (code, product) = match self.prebuilt_compiler(rev, Some(expected_sha))? {
            Some(p) => {
                fs::write(&log, format!("prebuilt pinned compiler: {}\n", p.display()))
                    .map_err(|e| format!("write {}: {e}", log.display()))?;
                (0, p)
            }
            None => {
                let cmd = vec![
                    "cargo".into(),
                    "build".into(),
                    "--locked".into(),
                    "--release".into(),
                    "--bin".into(),
                    "cinch".into(),
                    "--target-dir".into(),
                    target.to_string_lossy().into_owned(),
                ];
                let usage = self.run_cmd_measured(&cmd, &seed_source_root(&snapshot), &log, false, None)?;
                steps.push(StepTelemetry::from_usage("cargo_build_seed", &cmd[0], usage));
                (usage.exit_code, target.join("release/cinch"))
            }
        };
        if code == 0 && product.is_file() {
            sys::copy_preserving_meta(&product, &directory.join("cinch"))
                .map_err(|e| format!("copy seed binary: {e}"))?;
        } else {
            let _ = fs::remove_file(directory.join("cinch"));
        }
        let exe = record_build(&directory, &inputs, code, &log)?;
        self.emit_stage_telemetry(
            0,
            &directory,
            stage_started.elapsed().as_millis() as u64,
            &steps,
            false,
            2,
            &log,
        )?;
        Ok(exe)
    }

    pub fn build_seed_runtime(&self) -> Result<PathBuf, String> {
        let (archive, _) = self.build_seed_runtime_measured()?;
        Ok(archive)
    }

    fn build_seed_runtime_measured(&self) -> Result<(PathBuf, Option<StepTelemetry>), String> {
        if let Some(ref over) = self.override_seed_runtime {
            return Ok((over.clone(), None));
        }
        let (lock, _) = self.seed_inputs()?;
        let snapshot_id = sha256::digest(lock.to_python_default().as_bytes());
        let snapshot = self.build.join("seed-sources").join(snapshot_id);
        let expected_sha = lock.get_str("source_sha256").unwrap_or("");
        if source_hash(&self.seed_sources(&snapshot)?) != expected_sha {
            return Err("the seed runtime source differs from the pinned seed".into());
        }
        let seed_root = seed_source_root(&snapshot);
        let runtime = seed_root.join("runtime");
        let archive = runtime.join("target/release/libcinchruntime.a");
        let log = self.build.join("stage0/runtime-build.log");
        let cmd = vec![
            "cargo".into(),
            "build".into(),
            "--locked".into(),
            "--release".into(),
            "--manifest-path".into(),
            runtime.join("Cargo.toml").to_string_lossy().into_owned(),
            "--target-dir".into(),
            runtime.join("target").to_string_lossy().into_owned(),
        ];
        let usage = self.run_cmd_measured(&cmd, &seed_root, &log, false, None)?;
        if usage.exit_code != 0 || !archive.is_file() {
            return Err(format!(
                "the optimized seed runtime did not build: {}",
                log.display()
            ));
        }
        let archive_mtime = fs::metadata(&archive)
            .and_then(|m| m.modified())
            .map_err(|e| format!("stat {}: {e}", archive.display()))?;
        let mut sources = vec![runtime.join("Cargo.toml")];
        if let Ok(src_files) = sys::walk_files(&runtime.join("src")) {
            sources.extend(src_files);
        }
        for src in sources {
            if let Ok(m) = fs::metadata(&src).and_then(|m| m.modified()) {
                if m > archive_mtime {
                    return Err("the optimized seed runtime is older than its source".into());
                }
            }
        }
        Ok((archive, Some(StepTelemetry::from_usage("build_seed_runtime", &cmd[0], usage))))
    }

    pub fn build_pins(&self) -> Result<(), String> {
        self.build_seed()?;
        self.build_seed_runtime()?;
        self.runtime_provider()?;
        println!("bootstrap: pin-keyed artifacts built");
        Ok(())
    }

    pub fn hydrate(&self, source: &Path) -> Result<(), String> {
        if !source.is_dir() {
            return Err(format!("no prebuilt bootstrap tree at {}", source.display()));
        }
        let mut copied = Vec::new();
        for &name in PIN_KEYED {
            let origin = source.join(name);
            let target = self.build.join(name);
            if !origin.is_dir() {
                continue;
            }
            let children: Vec<PathBuf> = if name == "stage0" {
                vec![origin.clone()]
            } else {
                let mut dirs: Vec<PathBuf> = fs::read_dir(&origin)
                    .map_err(|e| format!("read {}: {e}", origin.display()))?
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.is_dir())
                    .collect();
                dirs.sort();
                dirs
            };
            for child in children {
                let destination = if name == "stage0" {
                    target.clone()
                } else {
                    target.join(child.file_name().unwrap())
                };
                if destination.exists() {
                    continue;
                }
                if let Some(parent) = destination.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("create {}: {e}", parent.display()))?;
                }
                let temporary = destination.with_file_name(format!(
                    "{}.hydrating",
                    destination.file_name().unwrap().to_string_lossy()
                ));
                let _ = fs::remove_dir_all(&temporary);
                let copy_src = if name == "stage0" { &origin } else { &child };
                sys::copy_tree(copy_src, &temporary)
                    .map_err(|e| format!("hydrate copy {}: {e}", copy_src.display()))?;
                make_writable_tree(&temporary);
                fs::rename(&temporary, &destination).map_err(|e| {
                    format!(
                        "rename {} -> {}: {e}",
                        temporary.display(),
                        destination.display()
                    )
                })?;
                if let Ok(rel) = destination.strip_prefix(&self.build) {
                    copied.push(rel.to_string_lossy().into_owned());
                }
            }
        }
        if copied.is_empty() {
            println!("bootstrap: hydrated nothing (already present)");
        } else {
            println!("bootstrap: hydrated {}", copied.join(", "));
        }
        Ok(())
    }

    pub fn collect_compiler_sources(
        &self, selected: Option<&crate::runtime_build::RuntimeArtifactAuthority>,
    ) -> Result<BTreeMap<String, Vec<u8>>, String> {
        let lock = self.library_provider_lock()?;
        let abi = lock.get_i64("runtime_abi").ok_or("missing runtime_abi")?;
        let mut files = BTreeMap::new();
        let compiler_dir = self.root.join("compiler");
        let mut compiler_entries: Vec<PathBuf> = fs::read_dir(&compiler_dir)
            .map_err(|e| format!("read {}: {e}", compiler_dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                name.starts_with("Cinch.") && name.ends_with(".cinch") && p.is_file()
            })
            .collect();
        compiler_entries.sort();
        for p in compiler_entries {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let data = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
            files.insert(name, data);
        }
        let mut abi_source = runtime_abi_source_for_root(&self.root, abi)?;
        // A genuine origin is not permission to bind a different root's native
        // inputs. Compare the one captured snapshot through the producer's
        // canonical framing; unavailable inputs leave logical collection intact.
        let selected = selected.filter(|artifact| self.seed_sources(&self.root).is_ok_and(
            |sources| artifact.matches_compiler_inputs(&sources, abi as u32, &self.host)));
        let runtime_identity = selected.map(|artifact| {
            let receipt = artifact.receipt();
            (receipt.runtime_abi(), receipt.archive_sha256(), receipt.source_sha256(), receipt.target())
        });
        let runtime_record = selected.map(|artifact| artifact.receipt().to_json().to_canonical());
        abi_source.extend_from_slice(runtime_abi_manifest::cinch_selected_runtime_declarations(
            runtime_identity, runtime_record.as_deref(),
        ).as_bytes());
        files.insert("Cinch.RuntimeAbi.cinch".into(), abi_source);
        files.insert("Cinch.Host.cinch".into(), host_source(&self.host)?);
        for &module in TOOLKIT {
            let p = self.root.join(format!("seed/prelude/Text/{module}.cinch"));
            let data = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
            files.insert(format!("Text.{module}.cinch"), data);
        }
        for &module in COMPILER_PRELUDE {
            let p = self
                .root
                .join(format!("seed/prelude/{}.cinch", module.replace('.', "/")));
            let data = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
            files.insert(format!("{module}.cinch"), data);
        }
        let main_path = self.root.join("compiler/programs/Run.Pipeline.cinch");
        files.insert(
            "Main.cinch".into(),
            fs::read(&main_path).map_err(|e| format!("read {}: {e}", main_path.display()))?,
        );
        files = stdlib_closure::resolve_stdlib_closure(&self.root, &files)?;

        let header = b"module Main where\n";
        let main_bytes = files.get("Main.cinch").ok_or("missing Main.cinch")?;
        let header_count = count_subslice(main_bytes, header);
        if header_count != 1 {
            return Err("the compiler entry must have one Main module header".into());
        }
        let modules: Vec<String> = files
            .keys()
            .filter(|k| k.ends_with(".cinch") && k.as_str() != "Main.cinch")
            .map(|k| k[..k.len() - 6].to_string())
            .collect();
        let mut imports = String::new();
        for (i, name) in modules.iter().enumerate() {
            imports.push_str(&format!("  import {name} as CompilerSource{i}\n"));
        }
        let new_main = replace_once_bytes(main_bytes, header, &[header, imports.as_bytes()].concat());
        files.insert("Main.cinch".into(), new_main);

        let mut epoch_inputs = vec![source_hash(&files), lock.to_python_default()];
        if let Some(ref lib_art) = self.library_artifact {
            epoch_inputs.push(
                sha256::file_hash(lib_art)
                    .map_err(|e| format!("hash {}: {e}", lib_art.display()))?,
            );
        }
        let epoch = sha256::digest(epoch_inputs.join("\n").as_bytes());
        let host_bytes = files.get("Cinch.Host.cinch").unwrap().clone();
        let mut updated_host = replace_once_bytes(
            &host_bytes,
            b"  export host-triple, host-os, host-arch, host-libc\n",
            b"  export host-triple, host-os, host-arch, host-libc, compiler-epoch\n",
        );
        updated_host.extend_from_slice(
            format!("  compiler-epoch :: String\n  compiler-epoch = \"{epoch}\"\n").as_bytes(),
        );
        files.insert("Cinch.Host.cinch".into(), updated_host);
        Ok(files)
    }

    pub fn compiler_sources(
        &self, selected: Option<&crate::runtime_build::RuntimeArtifactAuthority>,
    ) -> Result<BTreeMap<String, Vec<u8>>, String> {
        if let Some(ref frozen) = self.frozen_sources {
            Ok(frozen.clone())
        } else {
            self.collect_compiler_sources(selected)
        }
    }

    pub fn runtime_provider(&self) -> Result<ProviderInfo, String> {
        if let Some(ref hook) = self.provider_hook {
            return hook();
        }
        if let Some(ref art) = self.library_artifact {
            bootstrap_objects::artifact_provider(self, art)
        } else {
            bootstrap_objects::provider(self)
        }
    }

    pub fn pgo_workload(&self) -> Result<(PathBuf, String), String> {
        let data = pgo::workload_source(&self.root)?;
        let workload = sha256::digest(&data);
        let path = self
            .pgo_dir()
            .join("workload")
            .join(format!("toolkit-{workload}.cinch"));
        if !path.is_file() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create {}: {e}", parent.display()))?;
            }
            fs::write(&path, &data).map_err(|e| format!("write {}: {e}", path.display()))?;
        }
        Ok((path, workload))
    }

    pub fn pgo_profile(
        &self,
        family: &str,
        source: &str,
        ir: Option<&Path>,
    ) -> Result<Option<Json>, String> {
        let (_, workload) = self.pgo_workload()?;
        let (_, version) = pgo::profdata_tool()?;
        let profile = pgo::load(&self.pgo_dir(), source, family, &workload, &version);
        if let (Some(ref prof), Some(ir_path)) = (&profile, ir) {
            let ir_hash = sha256::file_hash(ir_path)
                .map_err(|e| format!("hash {}: {e}", ir_path.display()))?;
            if prof.get_str("ir_sha256") != Some(ir_hash.as_str()) {
                return Ok(None);
            }
        }
        Ok(profile)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pgo_train(
        &self,
        family: &str,
        source: &str,
        ir: &Path,
        trainer: &Path,
        directory: &Path,
        log: &Path,
        instrumented_seconds: Option<f64>,
        package: &Path,
    ) -> Result<Json, String> {
        let (profile, _) = self.pgo_train_measured(
            family,
            source,
            ir,
            trainer,
            directory,
            log,
            instrumented_seconds,
            package,
        )?;
        Ok(profile)
    }

    #[allow(clippy::too_many_arguments)]
    fn pgo_train_measured(
        &self,
        family: &str,
        source: &str,
        ir: &Path,
        trainer: &Path,
        directory: &Path,
        log: &Path,
        instrumented_seconds: Option<f64>,
        package: &Path,
    ) -> Result<(Json, StepTelemetry), String> {
        let (workload, workload_sha) = self.pgo_workload()?;
        let (_, version) = pgo::profdata_tool()?;
        let work = directory.join("pgo");
        let env_map = environment()?;
        let (profdata, seconds, usage) =
            pgo::train_measured(trainer, &workload, package, &work, &env_map, log)?;
        let ir_sha = sha256::file_hash(ir).map_err(|e| format!("hash {}: {e}", ir.display()))?;
        let dir_name = directory
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("stage");
        let profile = pgo::store(
            &self.pgo_dir(),
            source,
            family,
            &workload_sha,
            &ir_sha,
            &profdata,
            &format!("{dir_name}: instrumented link"),
            &version,
            instrumented_seconds,
            seconds,
        )?;
        let _ = fs::remove_dir_all(&work);
        println!(
            "{dir_name}: trained the {family} profile for {} ({} bytes) in {seconds:.1} s",
            &source[..source.len().min(12)],
            profile.get_u64("profdata_bytes").unwrap_or(0)
        );
        let step = StepTelemetry::from_usage(
            "pgo_train",
            &trainer.to_string_lossy(),
            usage,
        );
        Ok((profile, step))
    }

    pub fn shard_ir_wrapper(&self) -> PathBuf {
        if let Ok(explicit) = env::var("CINCH_SHARD_IR_BIN") {
            if !explicit.is_empty() {
                return sys::resolve_path(Path::new(&explicit));
            }
        }
        if let Some(bin) = sys::find_sibling_bin("cinch-shard-ir") {
            return sys::resolve_path(&bin);
        }
        sys::resolve_path(&self.root.join("tooling/shard-ir.sh"))
    }

    pub fn stage_link_environment(
        &self,
        append: Option<&str>,
        record: Option<&Path>,
    ) -> BTreeMap<String, String> {
        if self.shards <= 1 && append.is_none() {
            return BTreeMap::new();
        }
        let wrapper = self.shard_ir_wrapper();
        let mut real = env::var("CINCH_CLANG")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| sys::which("clang").map(|p| p.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "clang".into());
        if sys::resolve_path(Path::new(&real)) == wrapper {
            real = sys::which("clang")
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "clang".into());
        }
        let mut env_map = BTreeMap::new();
        env_map.insert("CINCH_CLANG".into(), wrapper.to_string_lossy().into_owned());
        env_map.insert("CINCH_CLANG_REAL".into(), real);
        env_map.insert("CINCH_BOOTSTRAP_JOBS".into(), self.jobs.to_string());
        env_map.insert("CINCH_BOOTSTRAP_SHARDS".into(), self.shards.to_string());
        env_map.insert(
            "CINCH_SHARD_PARTITION".into(),
            if self.stable_shards {
                "stable".into()
            } else {
                "balanced".into()
            },
        );
        if let Some(app) = append {
            env_map.insert("CINCH_CLANG_APPEND".into(), app.to_string());
        }
        if let Some(rec) = record {
            env_map.insert("CINCH_CLANG_RECORD".into(), rec.to_string_lossy().into_owned());
        }
        env_map
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pgo_relink(
        &self,
        exe: &Path,
        ir: &Path,
        record: &Path,
        source: &str,
        directory: &Path,
        log: &Path,
        defined: &BTreeSet<String>,
    ) -> Result<Json, String> {
        let (profile, _) = self.pgo_relink_measured(exe, ir, record, source, directory, log, defined)?;
        Ok(profile)
    }

    #[allow(clippy::too_many_arguments)]
    fn pgo_relink_measured(
        &self,
        exe: &Path,
        ir: &Path,
        record: &Path,
        source: &str,
        directory: &Path,
        log: &Path,
        defined: &BTreeSet<String>,
    ) -> Result<(Json, Vec<StepTelemetry>), String> {
        let mut steps = Vec::new();
        if !ir.is_file() {
            return Err("the seed did not retain the link input the PGO relink needs".into());
        }
        let profile = match self.pgo_profile("seed", source, Some(ir))? {
            Some(p) => p,
            None => {
                let package = pgo_base_interfaces(directory, defined)?;
                let (prof, train_step) =
                    self.pgo_train_measured("seed", source, ir, exe, directory, log, None, &package)?;
                steps.push(train_step);
                prof
            }
        };
        let dir_name = directory
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("stage");
        let prof_sha = profile.get_str("profdata_sha256").unwrap_or("");
        println!(
            "{dir_name}: relinking with profile {}",
            &prof_sha[..prof_sha.len().min(12)]
        );
        let (argv, cwd) = pgo::recorded_link(record)?;
        let wrapper = self.shard_ir_wrapper();
        let use_fl = sys::shlex_join(&pgo::use_flags(&profile, &self.pgo_dir()));
        let link_env = self.stage_link_environment(Some(&use_fl), None);
        let mut cmd = vec![wrapper.to_string_lossy().into_owned()];
        cmd.extend(argv);
        cmd.push("-o".into());
        cmd.push(exe.to_string_lossy().into_owned());
        let relink_usage = self.run_cmd_measured(&cmd, &cwd, log, true, Some(&link_env))?;
        steps.push(StepTelemetry::from_usage("pgo_relink", &cmd[0], relink_usage));
        if relink_usage.exit_code != 0 {
            return Err(format!(
                "the profile-use relink of {dir_name} failed (exit {}): {}",
                relink_usage.exit_code,
                log.display()
            ));
        }
        let startup_cmd = [exe.to_string_lossy().into_owned()];
        let startup_usage = self.run_cmd_measured(
            &startup_cmd,
            directory,
            log,
            true,
            None,
        )?;
        steps.push(StepTelemetry::from_usage("startup_check", &startup_cmd[0], startup_usage));
        if startup_usage.exit_code != 1 {
            return Err(format!(
                "the profile-use compiler of {dir_name} does not start (invoked without arguments it returned {}, not 1)",
                startup_usage.exit_code
            ));
        }
        Ok((profile, steps))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn compile_seed_stage(
        &self,
        builder: &Path,
        sources: &Path,
        compiler: &Path,
        runtime: &Path,
        log: &Path,
        flags: &[String],
        link_env: &BTreeMap<String, String>,
    ) -> Result<i32, String> {
        let (code, _) = self.compile_seed_stage_measured(
            builder, sources, compiler, runtime, log, flags, link_env,
        )?;
        Ok(code)
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_seed_stage_measured(
        &self,
        builder: &Path,
        sources: &Path,
        compiler: &Path,
        runtime: &Path,
        log: &Path,
        flags: &[String],
        link_env: &BTreeMap<String, String>,
    ) -> Result<(i32, Vec<StepTelemetry>), String> {
        let mut steps = Vec::new();
        let env_opt = if link_env.is_empty() {
            None
        } else {
            Some(link_env)
        };
        if !flags.is_empty() {
            let mut cmd = vec![
                builder.to_string_lossy().into_owned(),
                "build".into(),
                sources.join("Main.cinch").to_string_lossy().into_owned(),
                "-o".into(),
                compiler.to_string_lossy().into_owned(),
                "--opt-level".into(),
                "2".into(),
            ];
            cmd.extend(flags.iter().cloned());
            let usage = self.run_cmd_measured(&cmd, sources, log, false, env_opt)?;
            steps.push(StepTelemetry::from_usage("seed_build", &cmd[0], usage));
            return Ok((usage.exit_code, steps));
        }

        let ir = compiler.with_extension("ll");
        let emit_cmd = vec![
            builder.to_string_lossy().into_owned(),
            "emit-ir".into(),
            sources.join("Main.cinch").to_string_lossy().into_owned(),
            "-o".into(),
            ir.to_string_lossy().into_owned(),
        ];
        let emit_usage = self.run_cmd_measured(&emit_cmd, sources, log, false, None)?;
        steps.push(StepTelemetry::from_usage("emit_ir", &emit_cmd[0], emit_usage));
        if emit_usage.exit_code != 0 {
            return Ok((emit_usage.exit_code, steps));
        }
        let manifest = read_json(&sources.join("build/Main.manifest.json"));
        let plan = manifest.get("link").and_then(|v| v.as_object());
        let valid_plan = match plan {
            Some(p) => {
                let words_ok = p
                    .get("words")
                    .and_then(|v| v.as_array())
                    .map_or(false, |arr| arr.iter().all(|w| w.as_str().is_some()));
                let native_empty = p
                    .get("native_objects")
                    .and_then(|v| v.as_array())
                    .map_or(false, |arr| arr.is_empty());
                let not_shared = p.get("shared").and_then(|v| v.as_bool()) == Some(false);
                words_ok && native_empty && not_shared
            }
            None => false,
        };
        if !valid_plan {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log) {
                let _ = writeln!(f, "the seed emitted an unsupported compiler link plan");
            }
            return Ok((1, steps));
        }
        let words: Vec<String> = plan.unwrap()["words"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_str().unwrap().to_string())
            .collect();
        let clang = link_env
            .get("CINCH_CLANG")
            .cloned()
            .or_else(|| env::var("CINCH_CLANG").ok().filter(|s| !s.is_empty()))
            .unwrap_or_else(|| "clang".into());
        let mut command = vec![
            clang,
            ir.to_string_lossy().into_owned(),
            "-O2".into(),
            runtime.to_string_lossy().into_owned(),
            "-o".into(),
            compiler.to_string_lossy().into_owned(),
        ];
        command.extend(words);
        if self.host.get_str("system") == Some("Linux") {
            command.extend(["-ldl".into(), "-lpthread".into(), "-lm".into()]);
        }
        let rt_lock_dir = runtime
            .parent()
            .and_then(|p| p.parent())
            .unwrap_or_else(|| Path::new("."));
        let rt_lock_path = rt_lock_dir.join(".cinch-runtime.lock");
        let rt_lock = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&rt_lock_path)
            .map_err(|e| format!("open {}: {e}", rt_lock_path.display()))?;
        flock_file(&rt_lock, LOCK_SH).map_err(|e| format!("flock {}: {e}", rt_lock_path.display()))?;
        let link_usage = self.run_cmd_measured(&command, sources, log, true, env_opt)?;
        steps.push(StepTelemetry::from_usage("clang_link", &command[0], link_usage));
        Ok((link_usage.exit_code, steps))
    }

    pub fn build_stage(&self, stage: u32) -> Result<PathBuf, String> {
        if stage == 0 {
            return self.build_seed();
        }
        let prev = self.build_stage(stage - 1)?;
        self.build_next_stage(stage, &prev)
    }

    pub fn build_next_stage(&self, stage: u32, builder: &Path) -> Result<PathBuf, String> {
        let candidate = self.runtime_provider()?;
        let selected = crate::base_artifact::selected_provider(self, &candidate.configuration, &candidate.identity)?;
        let files = self.compiler_sources(selected.runtime_artifact())?;
        if stage >= 2 {
            let source = self.build.join("stage1/compiler.cinch");
            let on_disk = fs::read(&source)
                .map_err(|e| format!("read {}: {e}", source.display()))?;
            if on_disk != bundle(&files) {
                return Err("compiler sources changed while preparing the stage chain".into());
            }
            return self.build_self(
                builder,
                &files,
                &self.build.join(format!("stage{stage}")),
                stage - 1,
                Some(&source),
                None,
                2,
                true,
                Some(&selected),
            );
        }
        let stage_started = Instant::now();
        let mut steps = Vec::new();
        let (runtime, rt_step) = self.build_seed_runtime_measured()?;
        if let Some(step) = rt_step {
            steps.push(step);
        }
        let src_sha = source_hash(&files);
        let mut input_map = BTreeMap::new();
        input_map.insert("protocol".into(), Json::Int(PROTOCOL as i128));
        input_map.insert("host".into(), self.host.clone());
        input_map.insert("source_sha256".into(), Json::Str(src_sha.clone()));
        input_map.insert("library_provider".into(), selected.identity().clone());
        input_map.insert("source_provider_configuration".into(), selected.configuration().clone());
        input_map.insert(
            "builder_sha256".into(),
            Json::Str(sha256::file_hash(builder).map_err(|e| format!("hash builder: {e}"))?),
        );
        input_map.insert("built_by_stage".into(), Json::Int((stage - 1) as i128));
        input_map.insert("shard_count".into(), Json::Int(self.shards as i128));
        if self.stable_shards {
            input_map.insert("shard_partition".into(), Json::Str("stable".into()));
        }
        let s_flags = seed_flags();
        input_map.insert(
            "seed_flags".into(),
            Json::Array(s_flags.iter().cloned().map(Json::Str).collect()),
        );
        input_map.insert("seed_runtime_profile".into(), Json::Str("release".into()));
        input_map.insert(
            "seed_runtime_sha256".into(),
            Json::Str(sha256::file_hash(&runtime).map_err(|e| format!("hash runtime: {e}"))?),
        );
        let directory = self.build.join(format!("stage{stage}"));
        let compiler = directory.join("cinch");
        let seed_ir = compiler.with_extension("ll");
        let guided = self.pgo && self.pgo_seed;
        if guided {
            if let Some(profile) = self.pgo_profile("seed", &src_sha, None)? {
                input_map.insert("pgo".into(), pgo_inputs(&profile));
            }
        }
        let inputs = Json::Object(input_map.clone());
        if cached(&directory, &inputs) {
            let _ = fs::remove_file(&seed_ir);
            println!("stage{stage}: verified cached compiler");
            return Ok(compiler);
        }
        prepare_outputs(&directory)?;
        let log = directory.join("build.log");
        let sources = directory.join("sources");
        if sources.exists() {
            let _ = fs::remove_dir_all(&sources);
        }
        fs::create_dir_all(&sources).map_err(|e| format!("create {}: {e}", sources.display()))?;
        for (name, data) in &files {
            fs::write(sources.join(name), data)
                .map_err(|e| format!("write {name}: {e}"))?;
        }
        fs::write(directory.join("compiler.cinch"), bundle(&files))
            .map_err(|e| format!("write compiler.cinch: {e}"))?;

        let record = directory.join("seed-link.json");
        let append = if guided {
            let _ = fs::remove_file(&record);
            Some(sys::shlex_join(&pgo::generate_flags(
                &directory.join("pgo/raw"),
            )))
        } else {
            None
        };
        let link_env = self.stage_link_environment(
            append.as_deref(),
            if guided { Some(record.as_path()) } else { None },
        );
        let (code, compile_steps) = self.compile_seed_stage_measured(
            builder, &sources, &compiler, &runtime, &log, &s_flags, &link_env,
        )?;
        steps.extend(compile_steps);
        if code == 0 && guided {
            let mut defined: BTreeSet<String> = files
                .keys()
                .filter_map(|n| n.strip_suffix(".cinch").map(str::to_string))
                .collect();
            defined.extend(pgo::workload_modules());
            let (profile, relink_steps) = self.pgo_relink_measured(
                &compiler, &seed_ir, &record, &src_sha, &directory, &log, &defined,
            )?;
            steps.extend(relink_steps);
            input_map.insert("pgo".into(), pgo_inputs(&profile));
        }
        let final_inputs = Json::Object(input_map);
        record_build(&directory, &final_inputs, code, &log)?;
        self.emit_stage_telemetry(
            stage,
            &directory,
            stage_started.elapsed().as_millis() as u64,
            &steps,
            guided,
            2,
            &log,
        )?;
        let _ = fs::remove_file(&seed_ir);
        Ok(compiler)
    }

    pub fn link_directory(&self, ir: &Path, fingerprint: &str) -> Result<PathBuf, String> {
        let root = self.build.join("shards");
        fs::create_dir_all(&root).map_err(|e| format!("create {}: {e}", root.display()))?;
        let directory = root.join(&fingerprint[..16]);
        let shared = directory.join(ir.file_name().unwrap());
        if shared.is_file() && sha256::file_hash(&shared).ok().as_deref() == Some(fingerprint) {
            return Ok(shared);
        }
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p != directory {
                    let _ = fs::remove_dir_all(&p);
                }
            }
        }
        fs::create_dir_all(&directory).map_err(|e| format!("create {}: {e}", directory.display()))?;
        fs::copy(ir, &shared)
            .map_err(|e| format!("copy {} -> {}: {e}", ir.display(), shared.display()))?;
        Ok(shared)
    }

    pub fn prepare_link_ir(&self, ir: &Path, jobs: usize) -> Result<(PathBuf, Vec<PathBuf>), String> {
        let fingerprint = sha256::file_hash(ir).map_err(|e| format!("hash {}: {e}", ir.display()))?;
        let shared = self.link_directory(ir, &fingerprint)?;
        if jobs == 1 {
            return Ok((shared.clone(), vec![shared]));
        }
        let key = (shared.clone(), fingerprint, jobs, self.stable_shards);
        {
            let cache = self.link_shards.lock().unwrap();
            if cache.key.as_ref() == Some(&key)
                && cache.files.iter().all(|(p, exp)| {
                    p.is_file() && sha256::file_hash(p).ok().as_deref() == Some(exp.as_str())
                })
            {
                let paths = cache.files.iter().map(|(p, _)| p.clone()).collect();
                return Ok((shared, paths));
            }
        }
        let promote = if jobs > 1 { Some("cinchsh") } else { None };
        let shards = shard_ir::write_shards(
            &shared,
            shared.parent().unwrap(),
            jobs,
            "compiler",
            self.stable_shards,
            promote,
        )?;
        let mut hashes = Vec::with_capacity(shards.len());
        for p in &shards {
            let h = sha256::file_hash(p).map_err(|e| format!("hash {}: {e}", p.display()))?;
            hashes.push((p.clone(), h));
        }
        let mut cache = self.link_shards.lock().unwrap();
        cache.key = Some(key);
        cache.files = hashes;
        Ok((shared, shards))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_self(
        &self,
        builder: &Path,
        files: &BTreeMap<String, Vec<u8>>,
        directory: &Path,
        built_by_stage: u32,
        source: Option<&Path>,
        pgo_enabled: Option<bool>,
        opt_level: i32,
        publish_interfaces: bool,
        selected: Option<&crate::base_artifact::AdmittedSelectedProvider>,
    ) -> Result<PathBuf, String> {
        let fallback;
        let provider = match selected {
            Some(admitted) => admitted.provider(),
            None => { fallback = self.runtime_provider()?; &fallback },
        };
        let package = directory.join("base.cpk");
        let packed = fs::read(&provider.interface_package)
            .map_err(|e| format!("read {}: {e}", provider.interface_package.display()))?;
        let package_hash = sha256::digest(&packed);
        let expected_cpk = provider
            .identity
            .get("artifacts")
            .and_then(|a| a.get_str("library.cpk"));
        if expected_cpk != Some(package_hash.as_str()) {
            return Err("direct base interface package changed after admission".into());
        }
        let mut cfg_map = provider
            .configuration
            .as_object()
            .cloned()
            .unwrap_or_default();
        cfg_map.insert(
            "metadata".into(),
            Json::Str(sys::resolve_path(&package).to_string_lossy().into_owned()),
        );
        cfg_map.insert("metadata_sha256".into(), Json::Str(package_hash.clone()));
        cfg_map.insert("runtime_archive".into(),
            Json::Str(provider.runtime.to_string_lossy().into_owned()));
        let packed_configuration = Json::Object(cfg_map).to_canonical().into_bytes();
        let config_hash = sha256::digest(&packed_configuration);
        let runtime = &provider.runtime;
        let sources_sha = source_hash(files);

        let mut input_map = BTreeMap::new();
        input_map.insert("protocol".into(), Json::Int(PROTOCOL as i128));
        input_map.insert("host".into(), self.host.clone());
        input_map.insert("source_sha256".into(), Json::Str(sources_sha.clone()));
        input_map.insert(
            "builder_sha256".into(),
            Json::Str(sha256::file_hash(builder).map_err(|e| format!("hash builder: {e}"))?),
        );
        input_map.insert("built_by_stage".into(), Json::Int(built_by_stage as i128));
        input_map.insert("shard_count".into(), Json::Int(self.shards as i128));
        if self.stable_shards {
            input_map.insert("shard_partition".into(), Json::Str("stable".into()));
        }
        input_map.insert("interface_set_sha256".into(), Json::Str(package_hash.clone()));
        input_map.insert(
            "frontend_mode".into(),
            Json::Str("typed-ir-packed-objects".into()),
        );
        input_map.insert(
            "interface_package_sha256".into(),
            Json::Str(package_hash.clone()),
        );
        input_map.insert(
            "packed_object_configuration_sha256".into(),
            Json::Str(config_hash.clone()),
        );
        input_map.insert(
            "interface_output".into(),
            Json::Str(if publish_interfaces {
                "checked-package".into()
            } else {
                "none".into()
            }),
        );
        input_map.insert("library_provider".into(), provider.identity.clone());
        input_map.insert(
            "object_configuration_sha256".into(),
            Json::Str(config_hash),
        );
        input_map.insert(
            "runtime_archive_sha256".into(),
            Json::Str(sha256::file_hash(runtime).map_err(|e| format!("hash runtime: {e}"))?),
        );
        if opt_level != 2 {
            input_map.insert("clang_opt_level".into(), Json::Int(opt_level as i128));
        }

        let guided = pgo_enabled.unwrap_or(self.pgo);
        if guided {
            if let Some(cached_profile) = self.pgo_profile("cinch", &sources_sha, None)? {
                input_map.insert("pgo".into(), pgo_inputs(&cached_profile));
            }
        }
        let inputs = Json::Object(input_map.clone());
        let dir_name = directory
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("stage");
        if cached(directory, &inputs) {
            println!("{dir_name}: verified cached compiler");
            return Ok(directory.join("cinch"));
        }

        let stage_started = Instant::now();
        let mut steps = Vec::new();
        prepare_outputs(directory)?;
        pack_interfaces::publish(&package, &packed)?;
        let packed_objects = directory.join("base-objects.json");
        fs::write(&packed_objects, &packed_configuration)
            .map_err(|e| format!("write {}: {e}", packed_objects.display()))?;
        let source_path = match source {
            Some(p) => p.to_path_buf(),
            None => {
                let p = directory.join("compiler.cinch");
                fs::write(&p, bundle(files)).map_err(|e| format!("write {}: {e}", p.display()))?;
                p
            }
        };
        let log = directory.join("build.log");
        let ir = directory.join("compiler.ll");
        let exe = directory.join("cinch");
        let mode = if publish_interfaces {
            "--emit-ir-with-interfaces"
        } else {
            "--emit-ir-only"
        };
        let emit_step_name = if publish_interfaces {
            "emit_ir_with_interfaces"
        } else {
            "emit_ir_only"
        };
        let emit_cmd = vec![
            builder.to_string_lossy().into_owned(),
            mode.into(),
            "--interfaces".into(),
            package.to_string_lossy().into_owned(),
            "--objects".into(),
            packed_objects.to_string_lossy().into_owned(),
            source_path.to_string_lossy().into_owned(),
            ir.to_string_lossy().into_owned(),
        ];
        let emit_usage = self.run_cmd_measured(&emit_cmd, directory, &log, false, None)?;
        steps.push(StepTelemetry::from_usage(emit_step_name, &emit_cmd[0], emit_usage));
        let mut code = emit_usage.exit_code;
        if code != 0 {
            let diagnostics = directory.join("compiler.ll.diagnostics");
            if diagnostics.is_file() {
                let text = fs::read(&diagnostics)
                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                    .unwrap_or_default();
                let _ = write_json(&directory.join("requested-roots.json"), &requested_roots(&text));
            }
        }
        let mut profile = if guided && code == 0 {
            self.pgo_profile("cinch", &sources_sha, Some(&ir))?
        } else {
            None
        };
        if let Some(ref prof) = profile {
            let sha = prof.get_str("profdata_sha256").unwrap_or("");
            println!("{dir_name}: linking with profile {}", &sha[..sha.len().min(12)]);
        }
        if code == 0 {
            let clang = env::var("CINCH_CLANG")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "clang".into());
            let (link_ir, shards) = self.prepare_link_ir(&ir, self.shards)?;

            let do_link = |output: &Path, flags: &[String], sharded: bool, stem: &str, link_name: &str, steps: &mut Vec<StepTelemetry>| -> Result<i32, String> {
                let objs = if sharded && self.shards > 1 {
                    Some(shard_ir::object_paths(directory, self.shards, stem))
                } else {
                    None
                };
                let mut command = if let Some(ref objs) = objs {
                    let env_map = environment()?;
                    let mut cache = shard_ir::object_cache(&clang, flags)?;
                    let (failure, shard_log, shard_usage) = shard_ir::compile_shards_measured(
                        &shards,
                        objs,
                        &clang,
                        opt_level,
                        self.jobs,
                        directory,
                        Some(&env_map),
                        flags,
                        cache.as_mut(),
                    )?;
                    let compile_step = if stem == "compiler" {
                        "clang_compile_shards"
                    } else {
                        "clang_instrumented_compile_shards"
                    };
                    steps.push(StepTelemetry::from_usage(compile_step, &clang, shard_usage));
                    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log) {
                        let _ = f.write_all(shard_log.as_bytes());
                    }
                    if failure != 0 {
                        return Ok(failure);
                    }
                    let mut cmd = vec![clang.clone()];
                    for o in objs {
                        cmd.push(o.to_string_lossy().into_owned());
                    }
                    cmd.push(provider.object.to_string_lossy().into_owned());
                    cmd.push(runtime.to_string_lossy().into_owned());
                    cmd.push("-o".into());
                    cmd.push(output.to_string_lossy().into_owned());
                    cmd.extend(flags.iter().cloned());
                    cmd
                } else {
                    let mut cmd = vec![
                        clang.clone(),
                        format!("-O{opt_level}"),
                        "-Wno-override-module".into(),
                    ];
                    cmd.extend(flags.iter().cloned());
                    cmd.push(link_ir.to_string_lossy().into_owned());
                    cmd.push(provider.object.to_string_lossy().into_owned());
                    cmd.push(runtime.to_string_lossy().into_owned());
                    cmd.push("-o".into());
                    cmd.push(output.to_string_lossy().into_owned());
                    cmd
                };
                if self.host.get_str("system") == Some("Linux") {
                    command.extend(["-ldl".into(), "-lpthread".into(), "-lm".into()]);
                }
                let link_usage = self.run_cmd_measured(&command, directory, &log, true, None)?;
                steps.push(StepTelemetry::from_usage(link_name, &command[0], link_usage));
                Ok(link_usage.exit_code)
            };

            if guided && profile.is_none() {
                let instrumented = directory.join("cinch.instrumented");
                let started = Instant::now();
                let gen_flags = pgo::generate_flags(&directory.join("pgo/raw"));
                code = do_link(&instrumented, &gen_flags, true, "compiler.pgo", "clang_instrumented_link", &mut steps)?;
                let seconds = started.elapsed().as_secs_f64();
                if code == 0 {
                    let (prof, train_step) = self.pgo_train_measured(
                        "cinch",
                        &sources_sha,
                        &ir,
                        &instrumented,
                        directory,
                        &log,
                        Some(seconds),
                        &package,
                    )?;
                    steps.push(train_step);
                    profile = Some(prof);
                }
                let _ = fs::remove_file(&instrumented);
                if self.shards > 1 {
                    for o in shard_ir::object_paths(directory, self.shards, "compiler.pgo") {
                        let _ = fs::remove_file(o);
                    }
                }
            }
            if code == 0 {
                let use_fl = match &profile {
                    Some(prof) => pgo::use_flags(prof, &self.pgo_dir()),
                    None => Vec::new(),
                };
                code = do_link(&exe, &use_fl, true, "compiler", "clang_link", &mut steps)?;
            }
            let mut report = format!("clang-exit: {code}\n");
            if code == 0 {
                if sys::is_executable(&exe) {
                    let startup_cmd = [exe.to_string_lossy().into_owned()];
                    let startup_usage = self.run_cmd_measured(
                        &startup_cmd,
                        directory,
                        &log,
                        true,
                        None,
                    )?;
                    steps.push(StepTelemetry::from_usage("startup_check", &startup_cmd[0], startup_usage));
                    let startup = startup_usage.exit_code;
                    report.push_str(&format!("artifact-exit: {startup}\n"));
                    code = if startup == 1 {
                        0
                    } else if startup != 0 {
                        startup
                    } else {
                        1
                    };
                } else {
                    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log) {
                        let _ = f.write_all(b"linker succeeded without a runnable compiler\n");
                    }
                    code = 1;
                }
            }
            fs::write(directory.join("link-report.txt"), &report)
                .map_err(|e| format!("write link-report.txt: {e}"))?;
        }
        if let Some(ref prof) = profile {
            input_map.insert("pgo".into(), pgo_inputs(prof));
        }
        let built = record_build(directory, &Json::Object(input_map), code, &log)?;
        self.emit_stage_telemetry(
            built_by_stage + 1,
            directory,
            stage_started.elapsed().as_millis() as u64,
            &steps,
            guided,
            opt_level,
            &log,
        )?;
        Ok(built)
    }

    pub fn smoke(&self, stage: u32, compiler: &Path) -> Result<(), String> {
        let directory = self.build.join("smoke").join(format!("stage{stage}"));
        fs::create_dir_all(&directory).map_err(|e| format!("create {}: {e}", directory.display()))?;
        let fib_src = fs::read_to_string(self.root.join("examples/compiler/fib.cinch"))
            .map_err(|e| format!("read fib.cinch: {e}"))?;
        let cases: [(&str, &str, Option<i32>); 3] = [
            ("fib", &fib_src, Some(0)),
            (
                "precedence",
                "module Main where\n  main :: Int\n  main = 2 + 3 * 4\n",
                Some(14),
            ),
            (
                "refusal",
                "module Main where\n  main :: Int\n  main = unknown-name\n",
                None,
            ),
        ];
        for (name, source_text, expected) in cases {
            let case = directory.join(name);
            fs::create_dir_all(&case).map_err(|e| format!("create {}: {e}", case.display()))?;
            let source = case.join("Main.cinch");
            fs::write(&source, source_text)
                .map_err(|e| format!("write {}: {e}", source.display()))?;
            let exe = case.join("program");
            for out_name in [
                "program",
                "program.ll",
                "program.ll.diagnostics",
                "report.txt",
            ] {
                let _ = fs::remove_file(case.join(out_name));
            }
            let command = if stage == 0 {
                vec![
                    compiler.to_string_lossy().into_owned(),
                    "build".into(),
                    source.to_string_lossy().into_owned(),
                    "-o".into(),
                    exe.to_string_lossy().into_owned(),
                ]
            } else {
                vec![
                    compiler.to_string_lossy().into_owned(),
                    source.to_string_lossy().into_owned(),
                    case.join("program.ll").to_string_lossy().into_owned(),
                    exe.to_string_lossy().into_owned(),
                    case.join("report.txt").to_string_lossy().into_owned(),
                ]
            };
            let compile_log = case.join("compile.log");
            let code = self.run_cmd(&command, &case, &compile_log, false, None)?;
            match expected {
                None => {
                    let diagnostics = case.join(if stage == 0 {
                        "compile.log"
                    } else {
                        "program.ll.diagnostics"
                    });
                    let expected_code = if stage == 0 { 1 } else { 4 };
                    let diag_ok = diagnostics.is_file()
                        && fs::read(&diagnostics)
                            .map(|b| String::from_utf8_lossy(&b).contains("unknown-name"))
                            .unwrap_or(false);
                    if code != expected_code || exe.exists() || !diag_ok {
                        return Err(format!(
                            "stage{stage} did not give a named refusal for the invalid smoke program\n{}",
                            failure_evidence(&[&compile_log, &diagnostics])
                        ));
                    }
                }
                Some(exp) => {
                    if code != 0 || !exe.is_file() {
                        return Err(format!(
                            "stage{stage} failed the {name} smoke compile (exit {code})\n{}",
                            failure_evidence(&[
                                &compile_log,
                                &case.join("program.ll.diagnostics"),
                                &case.join("report.txt"),
                            ])
                        ));
                    }
                    let run_log = case.join("run.log");
                    let answer = self.run_cmd(
                        &[exe.to_string_lossy().into_owned()],
                        &case,
                        &run_log,
                        false,
                        None,
                    )?;
                    if answer != exp {
                        return Err(format!(
                            "stage{stage} {name}: expected {exp}, got {answer}\n{}",
                            failure_evidence(&[&run_log])
                        ));
                    }
                }
            }
            println!("stage{stage}: {name} smoke passed");
        }
        Ok(())
    }

    pub fn require_compiler_interfaces(
        &self,
        directory: &Path,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Vec<(String, String, Json)>, String> {
        let expected: BTreeSet<String> = files
            .keys()
            .filter_map(|name| name.strip_suffix(".cinch").map(str::to_string))
            .collect();
        let runtime_abi = self
            .library_provider_lock()?
            .get_i64("runtime_abi")
            .ok_or("missing runtime_abi")?;
        let package = directory.join("compiler.ll.cpk");
        if !package.is_file() {
            return Err(format!(
                "missing actual compiler interface package: {}",
                package.display()
            ));
        }
        let checked_rows = |path: &Path| -> Result<Vec<(String, String, Json)>, String> {
            let bytes = fs::read(path).map_err(|e| format!("{e}"))?;
            let rows = PackedInterfaces::parse(&bytes)?.documents()?;
            let mut seen = BTreeSet::new();
            for (name, identity, doc) in &rows {
                validate_contract(doc, runtime_abi)?;
                if doc.get_str("module") != Some(name.as_str())
                    || interface_hash(doc)? != *identity
                    || !seen.insert(name.clone())
                {
                    return Err(format!("invalid packed interface identity: {name}"));
                }
            }
            Ok(rows)
        };
        let res = (|| -> Result<Vec<(String, String, Json)>, String> {
            let produced = checked_rows(&package)?;
            let mut contracts = BTreeMap::new();
            for (name, _, doc) in &produced {
                contracts.insert(name.clone(), doc.clone());
            }
            let got: BTreeSet<String> = contracts.keys().cloned().collect();
            if got != expected {
                let diff: Vec<String> = got.symmetric_difference(&expected).cloned().collect();
                return Err(format!("compiler interface modules differ: {diff:?}"));
            }
            for (name, doc) in &contracts {
                let exports = doc.get("exports").and_then(|v| v.as_object());
                let nonempty = exports.map_or(false, |e| {
                    ["values", "types", "signatures", "instances"]
                        .iter()
                        .any(|k| {
                            e.get(*k)
                                .and_then(|v| v.as_array())
                                .map_or(false, |a| !a.is_empty())
                        })
                });
                if !nonempty {
                    return Err(format!(
                        "compiler module has an empty checked export surface: {name}"
                    ));
                }
            }
            let mut base = BTreeMap::new();
            for (name, _, doc) in checked_rows(&directory.join("base.cpk"))? {
                base.insert(name, doc);
            }
            verify_dependencies(&contracts, &base)?;
            Ok(produced)
        })();
        res.map_err(|e| format!("invalid compiler interface dependency chain: {e}"))
    }

    pub fn check_interface_consumer(
        &self,
        directory: &Path,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), String> {
        let compiled = self.require_compiler_interfaces(directory, files)?;
        let case = directory.join("interface-consumer");
        fs::create_dir_all(&case).map_err(|e| format!("create {}: {e}", case.display()))?;
        let source = case.join("Main.cinch");
        let main_bytes = files.get("Main.cinch").ok_or("missing Main.cinch")?;
        fs::write(&source, main_bytes).map_err(|e| format!("write {}: {e}", source.display()))?;

        let base_bytes = fs::read(directory.join("base.cpk"))
            .map_err(|e| format!("read base.cpk: {e}"))?;
        let mut rows: BTreeMap<String, (String, String, Json)> = BTreeMap::new();
        for (name, id, doc) in PackedInterfaces::parse(&base_bytes)?.documents()? {
            rows.insert(name.clone(), (name, id, doc));
        }
        for (name, id, doc) in compiled {
            rows.insert(name.clone(), (name, id, doc));
        }
        rows.remove("Main");
        let sorted_rows: Vec<(String, String, Json)> = rows.into_values().collect();
        let manifest = case.join("interfaces.cpk");
        pack_interfaces::publish(&manifest, &pack_interfaces::pack(&sorted_rows, None)?)?;

        let output = case.join("entry");
        let diagnostics = case.join("entry.diagnostics");
        let _ = fs::remove_file(&diagnostics);
        let cmd = vec![
            directory.join("cinch").to_string_lossy().into_owned(),
            "--check-types".into(),
            "--interfaces".into(),
            manifest.to_string_lossy().into_owned(),
            source.to_string_lossy().into_owned(),
            output.to_string_lossy().into_owned(),
        ];
        let code = self.run_cmd(&cmd, &case, &case.join("check.log"), false, None)?;
        let empty_diag = diagnostics.is_file()
            && fs::metadata(&diagnostics).map(|m| m.len() == 0).unwrap_or(false);
        if code != 0 || !empty_diag {
            return Err(format!(
                "self-built compiler cannot consume its actual compiler interfaces: {}",
                diagnostics.display()
            ));
        }
        write_json(
            &case.join("checked.json"),
            &json::obj([
                ("status", Json::Str("passed".into())),
                (
                    "compiler_sha256",
                    Json::Str(
                        sha256::file_hash(&directory.join("cinch"))
                            .map_err(|e| format!("hash cinch: {e}"))?,
                    ),
                ),
                (
                    "manifest_sha256",
                    Json::Str(
                        sha256::file_hash(&manifest).map_err(|e| format!("hash manifest: {e}"))?,
                    ),
                ),
                (
                    "source_sha256",
                    Json::Str(
                        sha256::file_hash(&source).map_err(|e| format!("hash source: {e}"))?,
                    ),
                ),
            ]),
        )?;
        println!("bootstrap: self-built compiler checks its entry using emitted compiler interfaces");
        Ok(())
    }

    pub fn check_changed_source(&self) -> Result<(), String> {
        let candidate = self.runtime_provider()?;
        let selected = crate::base_artifact::selected_provider(self, &candidate.configuration, &candidate.identity)?;
        let mut files = self.compiler_sources(selected.runtime_artifact())?;
        let marker = b"  rung = \"bootstrap.check\"";
        let changed_marker = b"  rung = \"bootstrap.check.changed-source\"";
        let name = "Cinch.Check.cinch";
        let check_bytes = files
            .get(name)
            .ok_or("update the changed-source probe for Cinch.Check's diagnostic label")?;
        if count_subslice(check_bytes, marker) != 1 {
            return Err(
                "update the changed-source probe for Cinch.Check's diagnostic label".into(),
            );
        }
        let updated = replace_once_bytes(check_bytes, marker, changed_marker);
        files.insert(name.into(), updated);
        let directory = self.build.join("changed-source/stage2");
        let compiler = self.build_self(
            &self.build.join("stage2/cinch"),
            &files,
            &directory,
            2,
            None,
            Some(false),
            0,
            false,
            Some(&selected),
        )?;
        self.verify_changed_source_probe(&directory, &compiler, &files)
    }

    pub fn verify_changed_source_probe(
        &self,
        directory: &Path,
        compiler: &Path,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), String> {
        let case = directory.join("probe");
        fs::create_dir_all(&case).map_err(|e| format!("create {}: {e}", case.display()))?;
        let evidence = case.join("checked.json");
        let _ = fs::remove_file(&evidence);
        let source = case.join("Main.cinch");
        fs::write(&source, "module Main where\n  main :: Int\n  main = True\n")
            .map_err(|e| format!("write {}: {e}", source.display()))?;
        let exe = case.join("program");
        let ir = case.join("program.ll");
        let report = case.join("report.txt");
        let diagnostics = case.join("program.ll.diagnostics");
        for out in [&exe, &ir, &report, &diagnostics] {
            let _ = fs::remove_file(out);
        }
        let cmd = vec![
            compiler.to_string_lossy().into_owned(),
            source.to_string_lossy().into_owned(),
            ir.to_string_lossy().into_owned(),
            exe.to_string_lossy().into_owned(),
            report.to_string_lossy().into_owned(),
        ];
        let code = self.run_cmd(&cmd, &case, &case.join("compile.log"), false, None)?;
        let diag_text = fs::read(&diagnostics)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        if code != 4
            || exe.exists()
            || !diagnostics.is_file()
            || !diag_text.contains("bootstrap.check.changed-source")
            || !diag_text.contains("type mismatch")
        {
            return Err(
                "the compiler built from changed sources did not show the changed diagnostic behavior"
                    .into(),
            );
        }
        write_json(
            &evidence,
            &json::obj([
                ("source_sha256", Json::Str(source_hash(files))),
                (
                    "compiler_sha256",
                    Json::Str(
                        sha256::file_hash(compiler).map_err(|e| format!("hash compiler: {e}"))?,
                    ),
                ),
                (
                    "diagnostics_sha256",
                    Json::Str(
                        sha256::file_hash(&diagnostics)
                            .map_err(|e| format!("hash diagnostics: {e}"))?,
                    ),
                ),
            ]),
        )?;
        println!("bootstrap: changed compiler source rebuilt and changed executable behavior");
        Ok(())
    }

    pub fn check_fixed_point(&self) -> Result<(), String> {
        let mut compiler = self.build_seed()?;
        self.smoke(0, &compiler)?;
        for stage in [1u32, 2, 3] {
            compiler = self.build_next_stage(stage, &compiler)?;
            self.smoke(stage, &compiler)?;
        }
        let second = self.build.join("stage2");
        let third = self.build.join("stage3");
        let h2 = sha256::file_hash(&second.join("cinch")).map_err(|e| format!("hash stage2: {e}"))?;
        let h3 = sha256::file_hash(&third.join("cinch")).map_err(|e| format!("hash stage3: {e}"))?;
        if h2 != h3 {
            return Err("stage-2 and stage-3 compiler executables differ".into());
        }
        if !sha256::same_file_bytes(&second.join("compiler.ll"), &third.join("compiler.ll"))
            .map_err(|e| format!("compare compiler.ll: {e}"))?
        {
            return Err("stage-2 and stage-3 LLVM IR differ".into());
        }
        if !sha256::same_file_bytes(
            &second.join("compiler.ll.cpk"),
            &third.join("compiler.ll.cpk"),
        )
        .map_err(|e| format!("compare compiler.ll.cpk: {e}"))?
        {
            return Err("canonical stage-2/stage-3 interface packages differ".into());
        }
        let candidate = self.runtime_provider()?;
        let selected = crate::base_artifact::selected_provider(self, &candidate.configuration, &candidate.identity)?;
        let files = self.compiler_sources(selected.runtime_artifact())?;
        self.check_interface_consumer(&third, &files)?;
        self.check_changed_source()?;
        println!("bootstrap: stages 2 and 3 reached a fixed point");
        Ok(())
    }

    pub fn status(&self) -> Result<(), String> {
        for stage in 0..4u32 {
            let directory = self.build.join(format!("stage{stage}"));
            let record = read_json(&directory.join("stage.json"));
            let mut status = record
                .get_str("status")
                .unwrap_or("not built")
                .to_string();
            let inputs = record
                .get("inputs")
                .cloned()
                .unwrap_or_else(|| Json::Object(BTreeMap::new()));
            let selected = if stage > 0 && status == "built" {
                let configuration = inputs.get("source_provider_configuration").cloned()
                    .unwrap_or_else(|| read_json(&directory.join("base-objects.json")));
                inputs.get("library_provider").and_then(|identity|
                    crate::base_artifact::selected_provider(self, &configuration, identity).ok())
            } else { None };
            if status == "built" && !cached(&directory, &inputs) {
                status = "invalid artifacts".into();
            } else if status == "built" && inputs.get_i64("protocol") != Some(PROTOCOL) {
                status = "stale stage protocol".into();
            } else if status == "built"
                && stage > 0
                && inputs.get_str("source_sha256")
                    != Some(source_hash(&self.compiler_sources(selected.as_ref().and_then(|provider| provider.runtime_artifact()))?).as_str())
            {
                status = "stale sources".into();
            } else if status == "built"
                && stage == 0
                && inputs.get("seed") != Some(&self.seed_inputs()?.0)
            {
                status = "stale seed".into();
            } else if status == "built"
                && stage >= 2
                && self.library_artifact.is_some()
                && inputs.get("library_provider") != Some(&self.runtime_provider()?.identity)
            {
                status = "different explicit library artifact".into();
            } else if status == "built" && stage >= 2 && self.library_artifact.is_none() {
                let lp = inputs.get("library_provider");
                let lock = read_json(&self.root.join("compiler/pins/library-provider.lock.json"));
                let roots_sha =
                    sha256::file_hash(&self.root.join("compiler/pins/library-object-roots.json"))
                        .unwrap_or_default();
                if lp.and_then(|v| v.get("producer")) != Some(&lock)
                    || lp.and_then(|v| v.get_str("roots_sha256")) != Some(roots_sha.as_str())
                {
                    status = "stale library inputs".into();
                }
            }
            if status == "built" && inputs.get("host") != Some(&self.host) {
                status = "different build host".into();
            }
            let profile_suffix = match inputs
                .get("pgo")
                .and_then(|v| v.get_str("profdata_sha256"))
            {
                Some(sha) => format!(" (profile {})", &sha[..sha.len().min(12)]),
                None => String::new(),
            };
            println!("stage{stage}: {status}{profile_suffix}");
        }
        println!(
            "pgo: {} for this invocation; cache {}",
            if self.pgo { "on" } else { "off" },
            self.pgo_dir().display()
        );
        Ok(())
    }

    pub fn clean(&self, all: bool) -> Result<(), String> {
        if all {
            if self.build.exists() {
                fs::remove_dir_all(&self.build)
                    .map_err(|e| format!("remove {}: {e}", self.build.display()))?;
            }
            println!("bootstrap: cleaned {}", self.build.display());
            return Ok(());
        }
        for name in [
            "stage1",
            "stage2",
            "stage3",
            "smoke",
            "changed-source",
            "shards",
            "pgo",
            "shard-cache",
        ] {
            let p = self.build.join(name);
            if p.exists() {
                fs::remove_dir_all(&p)
                    .map_err(|e| format!("remove {}: {e}", p.display()))?;
            }
        }
        println!("bootstrap: cleaned stage outputs in {}", self.build.display());
        Ok(())
    }
}

// ---------------------------------------------------------------- pure helper functions

pub fn seed_source_root(directory: &Path) -> PathBuf {
    let working = directory.join(SEED_WORKING_TREE);
    if working.is_dir() {
        working
    } else {
        directory.join(SEED_TREE)
    }
}

pub fn collect_seed_sources(directory: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let root = seed_source_root(directory);
    let mut files = BTreeMap::new();
    for part in ["src", "prelude", "runtime/src"] {
        let base = root.join(part);
        for path in sys::walk_files(&base).map_err(|e| format!("walk {}: {e}", base.display()))? {
            let rel = path
                .strip_prefix(&base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let data = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            files.insert(format!("{SEED_TREE}/{part}/{rel}"), data);
        }
    }
    for part in [
        "Cargo.toml",
        "Cargo.lock",
        ".cargo/config.toml",
        "runtime/Cargo.toml",
        "runtime/Cargo.lock",
    ] {
        let p = root.join(part);
        let data = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
        files.insert(format!("{SEED_TREE}/{part}"), data);
    }
    let runtime_build_script = root.join("runtime/build.rs");
    if runtime_build_script.is_file() {
        files.insert(format!("{SEED_TREE}/runtime/build.rs"), fs::read(&runtime_build_script)
            .map_err(|e| format!("read {}: {e}", runtime_build_script.display()))?);
    }
    let manifest = files.get(&format!("{SEED_TREE}/Cargo.toml")).expect("collected native manifest");
    if seed_uses_bootstrap_library(manifest)? {
        let shared = "runtime/abi_source_manifest.rs";
        files.insert(format!("{SEED_TREE}/{shared}"),
            fs::read(root.join(shared)).map_err(|e| format!("read runtime ABI manifest: {e}"))?);
        for name in ["Cargo.toml", "Cargo.lock", "build.rs"] {
            let relative = format!("tools/cinch-bootstrap/{name}");
            let path = directory.join(&relative);
            if name == "Cargo.toml" || path.is_file() {
                files.insert(relative, fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?);
            }
        }
        let base = directory.join("tools/cinch-bootstrap/src");
        for path in sys::walk_files(&base).map_err(|e| format!("walk {}: {e}", base.display()))? {
            let relative = path.strip_prefix(directory).unwrap().to_string_lossy().replace('\\', "/");
            files.insert(relative, fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?);
        }
    }
    if root.join("build.rs").is_file() {
        let data = fs::read(root.join("build.rs")).map_err(|e| format!("read build.rs: {e}"))?;
        files.insert(NATIVE_BUILD_SCRIPT.into(), data);
        let grammar = directory.join(NATIVE_GRAMMAR);
        let has_binding = grammar.join("Cargo.toml").is_file();
        for &part in NATIVE_GRAMMAR_INPUTS {
            let rel = format!("{NATIVE_GRAMMAR}/{part}");
            let data = fs::read(directory.join(&rel)).map_err(|e| format!("read {rel}: {e}"))?;
            files.insert(rel, data);
        }
        if has_binding {
            for &part in NATIVE_GRAMMAR_BINDINGS {
                let rel = format!("{NATIVE_GRAMMAR}/{part}");
                let data =
                    fs::read(directory.join(&rel)).map_err(|e| format!("read {rel}: {e}"))?;
                files.insert(rel, data);
            }
        }
    }
    Ok(files)
}

fn seed_uses_bootstrap_library(manifest: &[u8]) -> Result<bool, String> {
    let manifest = std::str::from_utf8(manifest).map_err(|e| format!("native manifest is not UTF-8: {e}"))?;
    Ok(manifest.lines().any(|line| {
        let line = line.trim();
        line == "[dependencies.cinch-bootstrap]"
            || line.split_once('=').is_some_and(|(key, _)| key.trim() == "cinch-bootstrap")
    }))
}

pub fn source_hash(files: &BTreeMap<String, Vec<u8>>) -> String {
    source_hash_iter(files.iter().map(|(name, data)| (name.as_str(), data.as_slice())))
}

pub fn source_hash_iter<'a>(files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> String {
    let mut h = sha256::Sha256::new();
    for (name, data) in files {
        h.update(name.as_bytes());
        h.update(&[0]);
        h.update(data.len().to_string().as_bytes());
        h.update(&[0]);
        h.update(data);
    }
    h.hexdigest()
}

pub fn bundle(files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, (name, data)) in files.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(b"\n\n");
        }
        out.extend_from_slice(b"-- source: ");
        out.extend_from_slice(name.as_bytes());
        out.push(b'\n');
        out.extend_from_slice(data);
    }
    out.push(b'\n');
    out
}

pub fn environment() -> Result<BTreeMap<String, String>, String> {
    let mut env_map: BTreeMap<String, String> = env::vars().collect();
    let cargo_jobs = env::var("CINCH_CARGO_JOBS")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "1".into());
    env_map.insert("CARGO_BUILD_JOBS".into(), cargo_jobs);
    env_map.insert("RUST_TEST_THREADS".into(), "1".into());
    for profile in ["DEV", "TEST", "RELEASE"] {
        env_map.insert(format!("CARGO_PROFILE_{profile}_CODEGEN_UNITS"), "1".into());
    }
    let value = env_map
        .get("CINCH_HEAP_LIMIT")
        .cloned()
        .unwrap_or_else(|| "2G".into());
    validate_heap_limit(&value)?;
    env_map.insert("CINCH_HEAP_LIMIT".into(), value);
    Ok(env_map)
}

pub fn validate_heap_limit(value: &str) -> Result<u64, String> {
    if value.is_empty() {
        return Err("CINCH_HEAP_LIMIT must be a positive size at most 2G".into());
    }
    let bytes = value.as_bytes();
    let last = *bytes.last().unwrap();
    let (digits, mult): (&str, u64) = match last {
        b'K' | b'k' => (&value[..value.len() - 1], 1u64 << 10),
        b'M' | b'm' => (&value[..value.len() - 1], 1u64 << 20),
        b'G' | b'g' => (&value[..value.len() - 1], 1u64 << 30),
        b'0'..=b'9' => (value, 1u64),
        _ => return Err("CINCH_HEAP_LIMIT must be a positive size at most 2G".into()),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("CINCH_HEAP_LIMIT must be a positive size at most 2G".into());
    }
    let num: u128 = digits
        .parse()
        .map_err(|_| "CINCH_HEAP_LIMIT must be a positive size at most 2G".to_string())?;
    let amount = num.saturating_mul(mult as u128);
    if amount == 0 || amount > (2u128 << 30) {
        return Err("CINCH_HEAP_LIMIT must be positive and at most 2G".into());
    }
    Ok(amount as u64)
}

pub fn read_json(path: &Path) -> Json {
    match fs::read_to_string(path).ok().and_then(|t| json::parse(&t).ok()) {
        Some(v) => v,
        None => Json::Object(BTreeMap::new()),
    }
}

pub fn write_json(path: &Path, value: &Json) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, format!("{}\n", value.to_pretty()))
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path)
        .map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), path.display()))?;
    Ok(())
}

pub fn run_subprocess(
    command: &[String],
    cwd: &Path,
    log: &Path,
    append: bool,
    env_extra: Option<&BTreeMap<String, String>>,
) -> Result<i32, String> {
    Ok(run_subprocess_measured(command, cwd, log, append, env_extra)?.exit_code)
}

pub fn run_subprocess_measured(
    command: &[String],
    cwd: &Path,
    log: &Path,
    append: bool,
    env_extra: Option<&BTreeMap<String, String>>,
) -> Result<sys::ProcUsage, String> {
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let mut process_env = environment()?;
    if let Some(extra) = env_extra {
        for (k, v) in extra {
            process_env.insert(k.clone(), v.clone());
        }
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(log)
        .map_err(|e| format!("open {}: {e}", log.display()))?;
    let stderr_file = file.try_clone().map_err(|e| format!("clone log fd: {e}"))?;
    let mut cmd = Command::new(&command[0]);
    cmd.args(&command[1..])
        .current_dir(cwd)
        .env_clear()
        .envs(&process_env)
        .stdout(Stdio::from(file))
        .stderr(Stdio::from(stderr_file));
    sys::run_command_measured(&mut cmd).map_err(|e| format!("spawn {}: {e}", command[0]))
}

pub fn default_jobs() -> Result<usize, String> {
    let cores = sys::cpu_count();
    let active = build_slots::status().map(|v| v.len()).unwrap_or(0);
    let share = (cores / (active + 1)).max(1);
    Ok(((cores * 2) / 3).min(12).min(share).max(1))
}

pub fn resolve_jobs(flag: Option<i64>) -> Result<usize, String> {
    let val: Option<i64> = match flag {
        Some(v) => Some(v),
        None => match env::var("CINCH_BOOTSTRAP_JOBS") {
            Ok(s) if !s.is_empty() => Some(
                s.parse::<i64>()
                    .map_err(|_| "--jobs (or CINCH_BOOTSTRAP_JOBS) must be a positive integer")?,
            ),
            _ => None,
        },
    };
    let Some(jobs) = val else {
        return default_jobs();
    };
    if !(1..=256).contains(&jobs) {
        return Err("--jobs (or CINCH_BOOTSTRAP_JOBS) must be between 1 and 256".into());
    }
    Ok(jobs as usize)
}

pub fn resolve_pgo(flag: Option<bool>) -> Result<bool, String> {
    if let Some(v) = flag {
        return Ok(v);
    }
    let raw = env::var("CINCH_BOOTSTRAP_PGO").unwrap_or_default();
    let val = raw.trim().to_ascii_lowercase();
    if val.is_empty() {
        return Ok(PGO_DEFAULT);
    }
    match val.as_str() {
        "1" | "yes" | "on" | "true" => Ok(true),
        "0" | "no" | "off" | "false" => Ok(false),
        _ => Err("CINCH_BOOTSTRAP_PGO must be 0 or 1".into()),
    }
}

pub fn seed_flags() -> Vec<String> {
    env::var("CINCH_SEED_FLAGS")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

pub fn pgo_inputs(profile: &Json) -> Json {
    json::obj([
        (
            "profdata_sha256",
            profile.get("profdata_sha256").cloned().unwrap_or(Json::Null),
        ),
        (
            "workload_sha256",
            profile.get("workload_sha256").cloned().unwrap_or(Json::Null),
        ),
    ])
}

pub fn pgo_base_interfaces(directory: &Path, defined: &BTreeSet<String>) -> Result<PathBuf, String> {
    let build_dir = directory.join("sources/build");
    let mut cinchifs: Vec<PathBuf> = fs::read_dir(&build_dir)
        .map_err(|e| format!("read {}: {e}", build_dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("cinchif"))
        .collect();
    cinchifs.sort();
    let mut rows = Vec::new();
    for path in cinchifs {
        let doc = read_contract(&path)?;
        let module = doc
            .get_str("module")
            .ok_or("contract missing module")?
            .to_string();
        if defined.contains(&module) {
            continue;
        }
        let hash = interface_hash(&doc)?;
        rows.push((module, hash, doc));
    }
    if rows.is_empty() {
        return Err("no base interfaces to train the profile against".into());
    }
    let work = directory.join("pgo");
    fs::create_dir_all(&work).map_err(|e| format!("create {}: {e}", work.display()))?;
    let package = work.join("interfaces.cpk");
    pack_interfaces::publish(&package, &pack_interfaces::pack(&rows, None)?)?;
    Ok(package)
}

pub fn required_artifacts(inputs: &Json) -> Vec<&'static str> {
    if inputs.get_i64("built_by_stage").unwrap_or(0) > 0 {
        let mut req = vec![
            "compiler.ll",
            "link-report.txt",
            "base.cpk",
            "base-objects.json",
        ];
        if inputs.get_str("interface_output") == Some("checked-package") {
            req.push("compiler.ll.cpk");
        }
        req
    } else if inputs.get("source_sha256").is_some() {
        vec!["compiler.cinch", "sources/build/Main.manifest.json"]
    } else {
        Vec::new()
    }
}

pub fn cached(directory: &Path, inputs: &Json) -> bool {
    let record = read_json(&directory.join("stage.json"));
    let exe = directory.join("cinch");
    if record.get_str("status") != Some("built")
        || record.get("inputs") != Some(inputs)
        || !sys::is_executable(&exe)
        || sha256::file_hash(&exe).ok().as_deref() != record.get_str("executable_sha256")
    {
        return false;
    }
    let Some(artifacts) = record.get("artifacts").and_then(|v| v.as_object()) else {
        return false;
    };
    for req in required_artifacts(inputs) {
        if !artifacts.contains_key(req) {
            return false;
        }
    }
    for (name, expected) in artifacts {
        let Some(exp_str) = expected.as_str() else {
            return false;
        };
        let p = directory.join(name);
        if !p.is_file() || sha256::file_hash(&p).ok().as_deref() != Some(exp_str) {
            return false;
        }
    }
    true
}

pub fn failure_evidence(paths: &[&Path]) -> String {
    let mut evidence = Vec::new();
    for &path in paths {
        if path.is_file() {
            if let Ok(file) = fs::File::open(path) {
                let reader = BufReader::new(file);
                let mut lines: VecDeque<String> = VecDeque::with_capacity(80);
                for line in reader.split(b'\n') {
                    let Ok(bytes) = line else { break };
                    let text = String::from_utf8_lossy(&bytes);
                    let trimmed = text.trim_end_matches('\r');
                    let clipped: String = trimmed.chars().take(2000).collect();
                    if lines.len() == 80 {
                        lines.pop_front();
                    }
                    lines.push_back(clipped);
                }
                if !lines.is_empty() {
                    let joined: Vec<String> = lines.into_iter().collect();
                    evidence.push(format!("{}:\n{}", path.display(), joined.join("\n")));
                }
            }
        }
    }
    evidence.join("\n")
}

pub fn record_build(
    directory: &Path,
    inputs: &Json,
    code: i32,
    log: &Path,
) -> Result<PathBuf, String> {
    let exe = directory.join("cinch");
    let required = required_artifacts(inputs);
    let mut good = code == 0
        && sys::is_executable(&exe)
        && required.iter().all(|name| directory.join(name).is_file());
    if good && inputs.get_i64("built_by_stage").unwrap_or(0) > 0 {
        let report = fs::read_to_string(directory.join("link-report.txt")).unwrap_or_default();
        good = report == "clang-exit: 0\nartifact-exit: 1\n";
    }
    let mut rec_map = BTreeMap::new();
    rec_map.insert(
        "status".into(),
        Json::Str(if good { "built".into() } else { "failed".into() }),
    );
    rec_map.insert("inputs".into(), inputs.clone());
    rec_map.insert("exit_code".into(), Json::Int(code as i128));
    rec_map.insert("log".into(), Json::Str(log.to_string_lossy().into_owned()));
    if good {
        rec_map.insert(
            "executable_sha256".into(),
            Json::Str(sha256::file_hash(&exe).map_err(|e| format!("hash exe: {e}"))?),
        );
        let mut arts = BTreeMap::new();
        for name in &required {
            let h = sha256::file_hash(&directory.join(name))
                .map_err(|e| format!("hash {name}: {e}"))?;
            arts.insert((*name).to_string(), Json::Str(h));
        }
        if let Ok(entries) = fs::read_dir(directory) {
            let mut shards: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    n.starts_with("compiler.shard") && n.ends_with(".o") && p.is_file()
                })
                .collect();
            shards.sort();
            for p in shards {
                let rel = p.strip_prefix(directory).unwrap().to_string_lossy().into_owned();
                let h = sha256::file_hash(&p).map_err(|e| format!("hash {rel}: {e}"))?;
                arts.insert(rel, Json::Str(h));
            }
        }
        if let Ok(all_files) = sys::walk_files(directory) {
            for p in all_files {
                if p.extension().and_then(|s| s.to_str()) == Some("cinchif") {
                    let rel = p.strip_prefix(directory).unwrap().to_string_lossy().into_owned();
                    let h = sha256::file_hash(&p).map_err(|e| format!("hash {rel}: {e}"))?;
                    arts.insert(rel, Json::Str(h));
                }
            }
        }
        rec_map.insert("artifacts".into(), Json::Object(arts));
    }
    write_json(&directory.join("stage.json"), &Json::Object(rec_map))?;
    let dir_name = directory
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("stage");
    if !good {
        let diagnostics = directory.join("compiler.ll.diagnostics");
        let report = directory.join("link-report.txt");
        let ev = failure_evidence(&[log, &diagnostics, &report]);
        return Err(format!("{dir_name} did not build (exit {code}).\n{ev}"));
    }
    println!("{dir_name}: built {}", exe.display());
    Ok(exe)
}

pub fn prepare_outputs(directory: &Path) -> Result<(), String> {
    fs::create_dir_all(directory).map_err(|e| format!("create {}: {e}", directory.display()))?;
    for name in [
        "cinch",
        "cinch.instrumented",
        "compiler.ll",
        "compiler.ll.diagnostics",
        "link-report.txt",
        "requested-roots.json",
        "seed-link.json",
        "compiler.ll.cpk",
        "base-interfaces.json",
        "objects.json",
    ] {
        let _ = fs::remove_file(directory.join(name));
    }
    if let Ok(entries) = fs::read_dir(directory) {
        for entry in entries.flatten() {
            let p = entry.path();
            let n = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if n.starts_with("compiler.shard") && p.is_file() {
                let _ = fs::remove_file(&p);
            }
        }
    }
    if let Ok(all_files) = sys::walk_files(directory) {
        for p in all_files {
            if p.extension().and_then(|s| s.to_str()) == Some("cinchif") {
                let _ = fs::remove_file(&p);
            }
        }
    }
    let _ = fs::remove_dir_all(directory.join("pgo"));
    Ok(())
}

pub fn runtime_abi_source(abi: i64) -> Result<Vec<u8>, String> {
    if !RUNTIME_ABIS.contains(&abi) {
        return Err(format!("unsupported compiler runtime ABI: {abi}"));
    }
    Ok(runtime_abi_manifest::logical_cinch_source(abi as u32).into_bytes())
}

/// Retain the actual runtime implementation identity in generated compiler inputs.
/// Missing source inputs disable physical observations without changing logical ABI checks.
pub fn runtime_abi_source_for_root(root: &Path, abi: i64) -> Result<Vec<u8>, String> {
    let mut source = runtime_abi_source(abi)?;
    source.extend_from_slice(runtime_abi_manifest::cinch_runtime_binding_code().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_foreign_operation_declarations().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_builtin_operation_declarations().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_builtin_cabi_declarations().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_builtin_result_promise_declarations().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_bytes_producer_declarations().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_cabi_leaf_declarations().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_nat_word_declarations().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_join_layout_declarations().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_allocator_declarations().as_bytes());
    source.extend_from_slice(runtime_abi_manifest::cinch_rc_declarations().as_bytes());
    let mut hash = sha256::Sha256::new();
    let available = runtime_abi_manifest::feed(
        abi as u32,
        |entry| fs::read(root.join(entry.relative_path)),
        |bytes| hash.update(bytes),
    );
    let implementation = available.ok().map(|()| hash.hexdigest());
    source.extend_from_slice(
        runtime_abi_manifest::cinch_identity_declarations(implementation.as_deref()).as_bytes()
    );
    Ok(source)
}

pub fn host_source(host: &Json) -> Result<Vec<u8>, String> {
    let system = host.get_str("system").unwrap_or("");
    let machine = host.get_str("machine").unwrap_or("");
    let os = match system {
        "Darwin" => "darwin",
        "Linux" => "linux",
        "Windows" => "windows",
        "FreeBSD" => "freebsd",
        _ => return Err(format!("unsupported build host for target profiles: {system:?}")),
    };
    let arch = match machine {
        "arm64" | "aarch64" => "aarch64",
        "x86_64" | "AMD64" | "x86" => "x86_64",
        _ => return Err(format!("unsupported build host architecture: {machine:?}")),
    };
    let libc = match os {
        "darwin" => "libSystem",
        "linux" => "glibc",
        "windows" => "msvcrt",
        _ => "none",
    };
    let vendor = match os {
        "darwin" => "apple",
        "windows" => "pc",
        _ => "unknown",
    };
    let family = match os {
        "darwin" => "darwin",
        "linux" => "linux-gnu",
        "windows" => "windows-msvc",
        other => other,
    };
    Ok(format!(
        "-- The machine this compiler was built on. The staged builder renders\n\
         -- this module from the build host before hashing the complete sources,\n\
         -- because `--target` defaults to the host and a compiled program cannot\n\
         -- ask Rust for its own triple. Nothing derives the target from it.\n\
         module Cinch.Host where\n\
         \x20 export host-triple, host-os, host-arch, host-libc\n\
         \x20 host-triple :: String\n\
         \x20 host-triple = \"{arch}-{vendor}-{family}\"\n\
         \x20 host-os :: String\n\
         \x20 host-os = \"{os}\"\n\
         \x20 host-arch :: String\n\
         \x20 host-arch = \"{arch}\"\n\
         \x20 host-libc :: String\n\
         \x20 host-libc = \"{libc}\"\n"
    )
    .into_bytes())
}

fn make_writable_tree(root: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::symlink_metadata(root) {
        if !meta.file_type().is_symlink() {
            let mode = meta.permissions().mode() | 0o200 | if meta.is_dir() { 0o100 } else { 0 };
            let _ = sys::set_mode(root, mode);
            if meta.is_dir() {
                if let Ok(entries) = fs::read_dir(root) {
                    for entry in entries.flatten() {
                        make_writable_tree(&entry.path());
                    }
                }
            }
        }
    }
}

fn count_subslice(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || needle.len() > haystack.len() {
        return 0;
    }
    let mut count = 0;
    let mut i = 0;
    while i + needle.len() <= haystack.len() {
        if &haystack[i..i + needle.len()] == needle {
            count += 1;
            i += needle.len();
        } else {
            i += 1;
        }
    }
    count
}

fn replace_once_bytes(haystack: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return haystack.to_vec();
    }
    for i in 0..=haystack.len() - needle.len() {
        if &haystack[i..i + needle.len()] == needle {
            let mut out = Vec::with_capacity(haystack.len() - needle.len() + replacement.len());
            out.extend_from_slice(&haystack[..i]);
            out.extend_from_slice(replacement);
            out.extend_from_slice(&haystack[i + needle.len()..]);
            return out;
        }
    }
    haystack.to_vec()
}

/// Lock the bootstrap tree exclusively (non-blocking), matching `bootstrap.py`.
pub fn lock_bootstrap_tree(build: &Path) -> Result<fs::File, String> {
    fs::create_dir_all(build).map_err(|e| format!("create {}: {e}", build.display()))?;
    let lock_path = build.join(".lock");
    let stage_lock = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&lock_path)
        .map_err(|e| format!("open {}: {e}", lock_path.display()))?;
    flock_file(&stage_lock, LOCK_EX | LOCK_NB).map_err(|_| {
        format!(
            "a test suite holds this tree's stage lock ({}); wait for tooling/run-stage-targets.sh to finish, or build with CINCH_BOOTSTRAP_BUILD set to another directory",
            lock_path.display()
        )
    })?;
    Ok(stage_lock)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepTelemetry {
    pub name: String,
    pub argv0: String,
    pub wall_ms: u64,
    pub user_cpu_ms: u64,
    pub sys_cpu_ms: u64,
    pub max_rss_bytes: u64,
    pub exit_code: i32,
}

impl StepTelemetry {
    pub fn from_usage(name: &str, argv0: &str, usage: sys::ProcUsage) -> Self {
        Self {
            name: name.to_string(),
            argv0: argv0.to_string(),
            wall_ms: usage.wall_ms,
            user_cpu_ms: usage.user_cpu_ms,
            sys_cpu_ms: usage.sys_cpu_ms,
            max_rss_bytes: usage.max_rss_bytes,
            exit_code: usage.exit_code,
        }
    }

    pub fn to_json(&self) -> Json {
        json::obj([
            ("name", Json::Str(self.name.clone())),
            ("argv0", Json::Str(self.argv0.clone())),
            ("wall_ms", Json::Int(self.wall_ms as i128)),
            ("user_cpu_ms", Json::Int(self.user_cpu_ms as i128)),
            ("sys_cpu_ms", Json::Int(self.sys_cpu_ms as i128)),
            ("max_rss_bytes", Json::Int(self.max_rss_bytes as i128)),
            ("exit_code", Json::Int(self.exit_code as i128)),
        ])
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IrStats {
    pub define_count: u64,
    pub global_count: u64,
    pub max_fn_bytes: u64,
    pub max_fn_name: String,
    pub pgo_hash_mismatch_warnings: u64,
}

impl IrStats {
    pub fn to_json(&self) -> Json {
        json::obj([
            ("define_count", Json::Int(self.define_count as i128)),
            ("global_count", Json::Int(self.global_count as i128)),
            ("max_fn_bytes", Json::Int(self.max_fn_bytes as i128)),
            ("max_fn_name", Json::Str(self.max_fn_name.clone())),
            (
                "pgo_hash_mismatch_warnings",
                Json::Int(self.pgo_hash_mismatch_warnings as i128),
            ),
        ])
    }
}

fn extract_llvm_fn_name(line: &[u8]) -> String {
    let Some(at_pos) = line.iter().position(|&b| b == b'@') else {
        return String::new();
    };
    let rest = &line[at_pos + 1..];
    let end = rest.iter().position(|&b| b == b'(').unwrap_or(rest.len());
    let raw = String::from_utf8_lossy(&rest[..end]);
    let trimmed = raw.trim();
    trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(trimmed)
        .to_string()
}

pub fn scan_ir_stats(ir_path: Option<&Path>, log_path: &Path) -> IrStats {
    let mut stats = IrStats::default();
    if let Some(ir) = ir_path {
        if let Ok(file) = fs::File::open(ir) {
            let mut reader = BufReader::with_capacity(64 * 1024, file);
            let mut buf = Vec::with_capacity(512);
            let mut in_fn = false;
            let mut cur_fn_bytes = 0u64;
            let mut cur_fn_name = String::new();
            loop {
                buf.clear();
                let Ok(n) = reader.read_until(b'\n', &mut buf) else {
                    break;
                };
                if n == 0 {
                    break;
                }
                if buf.starts_with(b"@") {
                    stats.global_count += 1;
                } else if buf.starts_with(b"define ") {
                    stats.define_count += 1;
                    in_fn = true;
                    cur_fn_bytes = n as u64;
                    cur_fn_name = extract_llvm_fn_name(&buf);
                    continue;
                }
                if in_fn {
                    cur_fn_bytes += n as u64;
                    let trimmed = buf
                        .iter()
                        .copied()
                        .take_while(|&b| b != b'\n' && b != b'\r')
                        .collect::<Vec<u8>>();
                    if trimmed.as_slice() == b"}" {
                        if cur_fn_bytes > stats.max_fn_bytes {
                            stats.max_fn_bytes = cur_fn_bytes;
                            stats.max_fn_name = std::mem::take(&mut cur_fn_name);
                        }
                        in_fn = false;
                        cur_fn_bytes = 0;
                    }
                }
            }
            if in_fn && cur_fn_bytes > stats.max_fn_bytes {
                stats.max_fn_bytes = cur_fn_bytes;
                stats.max_fn_name = cur_fn_name;
            }
        }
    }
    if log_path.is_file() {
        if let Ok(file) = fs::File::open(log_path) {
            let mut reader = BufReader::new(file);
            let mut line = String::new();
            loop {
                line.clear();
                let Ok(n) = reader.read_line(&mut line) else {
                    break;
                };
                if n == 0 {
                    break;
                }
                if line.to_ascii_lowercase().contains("hash mismatch") {
                    stats.pgo_hash_mismatch_warnings += 1;
                }
            }
        }
    }
    stats
}

pub fn collect_artifacts_bytes(directory: &Path) -> BTreeMap<String, Json> {
    let mut map = BTreeMap::new();
    for name in ["cinch", "cinch.ll", "compiler.ll", "base.cpk", "compiler.ll.cpk"] {
        let p = directory.join(name);
        if let Ok(meta) = fs::metadata(&p) {
            if meta.is_file() {
                map.insert(name.to_string(), Json::Int(meta.len() as i128));
            }
        }
    }
    if let Ok(entries) = fs::read_dir(directory) {
        let mut shards: Vec<(String, u64)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with("compiler.shard") && name.ends_with(".o") {
                    e.metadata()
                        .ok()
                        .filter(|m| m.is_file())
                        .map(|m| (name, m.len()))
                } else {
                    None
                }
            })
            .collect();
        shards.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, len) in shards {
            map.insert(name, Json::Int(len as i128));
        }
    }
    map
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

fn find_stage_baseline<'a>(baseline: &'a Json, stage: u32) -> Option<&'a Json> {
    let key = format!("stage{stage}");
    if let Some(entry) = baseline.get(&key) {
        return Some(entry);
    }
    if let Some(stages) = baseline.get("stages") {
        if let Some(entry) = stages.get(&key).or_else(|| stages.get(&stage.to_string())) {
            return Some(entry);
        }
    }
    if baseline.get_i64("stage") == Some(stage as i64) {
        return Some(baseline);
    }
    None
}

pub fn check_telemetry_warnings(stage: u32, telemetry: &Json, baseline_doc: &Json) -> Vec<String> {
    const MAX_FN_LIMIT: u64 = 5 * 1024 * 1024;
    let mut warnings = Vec::new();
    let Some(base) = find_stage_baseline(baseline_doc, stage) else {
        return warnings;
    };

    if let Some(ir_stats) = telemetry.get("ir_stats") {
        let max_fn = ir_stats.get_u64("max_fn_bytes").unwrap_or(0);
        if max_fn > MAX_FN_LIMIT {
            let fn_name = ir_stats.get_str("max_fn_name").unwrap_or("");
            warnings.push(format!(
                "telemetry WARNING: stage{stage} ir_stats.max_fn_bytes ({} / {}) exceeds 5 MiB limit (fn `{fn_name}`)",
                max_fn,
                format_bytes(max_fn)
            ));
        }
    }

    let cur_arts = telemetry.get("artifacts_bytes");
    let base_arts = base.get("artifacts_bytes");
    if let (Some(ca), Some(ba)) = (cur_arts, base_arts) {
        for key in ["compiler.ll", "cinch.ll", "base.cpk", "compiler.ll.cpk"] {
            if let (Some(cur), Some(prev)) = (ca.get_u64(key), ba.get_u64(key)) {
                if prev > 0 && (cur as f64) > (prev as f64) * 1.25 {
                    let pct = ((cur as f64 / prev as f64) - 1.0) * 100.0;
                    warnings.push(format!(
                        "telemetry WARNING: stage{stage} artifacts_bytes[\"{key}\"] grew +{pct:.1}% ({} -> {}, limit +25%)",
                        format_bytes(prev),
                        format_bytes(cur)
                    ));
                }
            }
        }
    }

    if let (Some(ct), Some(bt)) = (telemetry.get("totals"), base.get("totals")) {
        if let (Some(cur_rss), Some(base_rss)) =
            (ct.get_u64("peak_rss_bytes"), bt.get_u64("peak_rss_bytes"))
        {
            if base_rss > 0 && (cur_rss as f64) > (base_rss as f64) * 1.30 {
                let pct = ((cur_rss as f64 / base_rss as f64) - 1.0) * 100.0;
                warnings.push(format!(
                    "telemetry WARNING: stage{stage} peak_rss_bytes grew +{pct:.1}% ({} -> {}, limit +30%)",
                    format_bytes(base_rss),
                    format_bytes(cur_rss)
                ));
            }
        }
        let cur_cpu = ct.get_u64("user_cpu_ms").unwrap_or(0)
            + ct.get_u64("sys_cpu_ms").unwrap_or(0);
        let base_cpu = bt.get_u64("user_cpu_ms").unwrap_or(0)
            + bt.get_u64("sys_cpu_ms").unwrap_or(0);
        if base_cpu > 0 && (cur_cpu as f64) > (base_cpu as f64) * 1.20 {
            let pct = ((cur_cpu as f64 / base_cpu as f64) - 1.0) * 100.0;
            warnings.push(format!(
                "telemetry WARNING: stage{stage} total CPU grew +{pct:.1}% ({:.1}s -> {:.1}s, limit +20%)",
                base_cpu as f64 / 1000.0,
                cur_cpu as f64 / 1000.0
            ));
        }
    }

    warnings
}

impl BootstrapContext {
    #[allow(clippy::too_many_arguments)]
    pub fn emit_stage_telemetry(
        &self,
        stage: u32,
        directory: &Path,
        stage_wall_ms: u64,
        steps: &[StepTelemetry],
        pgo_on: bool,
        opt_level: i32,
        log: &Path,
    ) -> Result<Json, String> {
        let ts = sys::utc_timestamp_now();
        let mut host_map = self.host.as_object().cloned().unwrap_or_default();
        host_map.insert("cores".into(), Json::Int(sys::cpu_count() as i128));
        let config = json::obj([
            ("jobs", Json::Int(self.jobs as i128)),
            ("shards", Json::Int(self.shards as i128)),
            ("pgo", Json::Bool(pgo_on)),
            ("opt_level", Json::Int(opt_level as i128)),
        ]);
        let user_cpu_ms: u64 = steps.iter().map(|s| s.user_cpu_ms).sum();
        let sys_cpu_ms: u64 = steps.iter().map(|s| s.sys_cpu_ms).sum();
        let peak_rss_bytes: u64 = steps.iter().map(|s| s.max_rss_bytes).max().unwrap_or(0);
        let totals = json::obj([
            ("wall_ms", Json::Int(stage_wall_ms as i128)),
            ("user_cpu_ms", Json::Int(user_cpu_ms as i128)),
            ("sys_cpu_ms", Json::Int(sys_cpu_ms as i128)),
            ("peak_rss_bytes", Json::Int(peak_rss_bytes as i128)),
        ]);
        let steps_json = Json::Array(steps.iter().map(StepTelemetry::to_json).collect());
        let artifacts_map = collect_artifacts_bytes(directory);
        let artifacts_bytes = Json::Object(artifacts_map.clone());
        let ir_path = {
            let compiler_ll = directory.join("compiler.ll");
            let cinch_ll = directory.join("cinch.ll");
            if compiler_ll.is_file() {
                Some(compiler_ll)
            } else if cinch_ll.is_file() {
                Some(cinch_ll)
            } else {
                None
            }
        };
        let ir_stats = scan_ir_stats(ir_path.as_deref(), log).to_json();
        let telemetry = json::obj([
            ("schema", Json::Int(1)),
            ("stage", Json::Int(stage as i128)),
            ("timestamp_utc", Json::Str(ts.clone())),
            ("host", Json::Object(host_map)),
            ("config", config),
            ("totals", totals.clone()),
            ("steps", steps_json),
            ("artifacts_bytes", artifacts_bytes.clone()),
            ("ir_stats", ir_stats.clone()),
        ]);
        write_json(&directory.join("telemetry.json"), &telemetry)?;

        let jsonl_row = json::obj([
            ("schema", Json::Int(1)),
            ("stage", Json::Int(stage as i128)),
            ("timestamp_utc", Json::Str(ts)),
            ("totals", totals),
            ("artifacts_bytes", artifacts_bytes),
            ("ir_stats", ir_stats),
        ]);
        fs::create_dir_all(&self.build)
            .map_err(|e| format!("create {}: {e}", self.build.display()))?;
        let jsonl_path = self.build.join("telemetry.jsonl");
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&jsonl_path)
            .map_err(|e| format!("open {}: {e}", jsonl_path.display()))?;
        writeln!(f, "{}", jsonl_row.to_canonical())
            .map_err(|e| format!("write {}: {e}", jsonl_path.display()))?;

        let ll_bytes = artifacts_map
            .get("compiler.ll")
            .or_else(|| artifacts_map.get("cinch.ll"))
            .and_then(Json::as_u64)
            .unwrap_or(0);
        let cpk_bytes = artifacts_map
            .get("compiler.ll.cpk")
            .or_else(|| artifacts_map.get("base.cpk"))
            .and_then(Json::as_u64)
            .unwrap_or(0);
        let bin_bytes = artifacts_map
            .get("cinch")
            .and_then(Json::as_u64)
            .unwrap_or(0);
        let wall_s = stage_wall_ms as f64 / 1000.0;
        let cpu_s = (user_cpu_ms + sys_cpu_ms) as f64 / 1000.0;
        println!(
            "stage{stage} telemetry: wall {wall_s:.1}s | cpu {cpu_s:.1}s | rss {} | ll {} | cpk {} | bin {}",
            format_bytes(peak_rss_bytes),
            format_bytes(ll_bytes),
            format_bytes(cpk_bytes),
            format_bytes(bin_bytes),
        );

        let baseline_path = self
            .root
            .join("compiler/evidence/other/bootstrap-telemetry-baseline.json");
        if baseline_path.is_file() {
            let baseline_doc = read_json(&baseline_path);
            for warn in check_telemetry_warnings(stage, &telemetry, &baseline_doc) {
                eprintln!("{warn}");
            }
        }
        Ok(telemetry)
    }
}

#[cfg(test)]
mod telemetry_tests {
    use super::*;

    #[test]
    fn utc_epoch_formats_iso8601() {
        assert_eq!(sys::format_utc_epoch(0), "1970-01-01T00:00:00Z");
        assert_eq!(sys::format_utc_epoch(1_796_290_477), "2026-12-03T09:34:37Z");
    }

    #[test]
    fn scan_ir_stats_counts_defines_globals_max_fn_and_pgo_warnings() {
        let dir = sys::TempDir::new("telemetry-ir-").unwrap();
        let ir = dir.path().join("compiler.ll");
        let log = dir.path().join("build.log");
        let small_body = "  ret i64 0\n";
        let big_body = "  %1 = add i64 1, 2\n".repeat(10);
        let ir_text = format!(
            "@g1 = private constant [2 x i8] c\"a\\00\"\n\
             @g2 = private constant [2 x i8] c\"b\\00\"\n\
             define fastcc i64 @\"Foo.small\"(i64 %0) {{\n\
             {small_body}\
             }}\n\
             define internal i64 @\"Foo.big\"(i64 %0) {{\n\
             {big_body}\
             }}\n"
        );
        fs::write(&ir, &ir_text).unwrap();
        fs::write(
            &log,
            "warning: function control flow change detected (hash mismatch)\n\
             ordinary line\n\
             warning: function control flow change detected (hash mismatch)\n",
        )
        .unwrap();

        let stats = scan_ir_stats(Some(&ir), &log);
        assert_eq!(stats.define_count, 2);
        assert_eq!(stats.global_count, 2);
        assert_eq!(stats.max_fn_name, "Foo.big");
        assert!(stats.max_fn_bytes > 180);
        assert_eq!(stats.pgo_hash_mismatch_warnings, 2);
    }

    #[test]
    fn wait4_captures_usage_for_subprocess() {
        let dir = sys::TempDir::new("telemetry-wait4-").unwrap();
        let log = dir.path().join("cmd.log");
        let cmd = vec!["/bin/sh".into(), "-c".into(), "echo hello".into()];
        let usage = run_subprocess_measured(&cmd, dir.path(), &log, false, None).unwrap();
        assert_eq!(usage.exit_code, 0);
        assert!(usage.max_rss_bytes > 0);
        assert_eq!(fs::read_to_string(&log).unwrap().trim(), "hello");
    }

    #[test]
    fn threshold_warnings_fire_for_regressions() {
        let baseline = json::obj([(
            "stage3",
            json::obj([
                (
                    "totals",
                    json::obj([
                        ("user_cpu_ms", Json::Int(100_000)),
                        ("sys_cpu_ms", Json::Int(10_000)),
                        ("peak_rss_bytes", Json::Int(1_000_000_000)),
                    ]),
                ),
                (
                    "artifacts_bytes",
                    json::obj([
                        ("compiler.ll", Json::Int(80_000_000)),
                        ("compiler.ll.cpk", Json::Int(20_000_000)),
                    ]),
                ),
            ]),
        )]);
        let current = json::obj([
            (
                "totals",
                json::obj([
                    ("user_cpu_ms", Json::Int(130_000)),
                    ("sys_cpu_ms", Json::Int(15_000)),
                    ("peak_rss_bytes", Json::Int(1_400_000_000)),
                ]),
            ),
            (
                "artifacts_bytes",
                json::obj([
                    ("compiler.ll", Json::Int(110_000_000)),
                    ("compiler.ll.cpk", Json::Int(30_000_000)),
                ]),
            ),
            (
                "ir_stats",
                json::obj([
                    ("max_fn_bytes", Json::Int(6_000_000)),
                    ("max_fn_name", Json::Str("bad_fn".into())),
                ]),
            ),
        ]);
        let warnings = check_telemetry_warnings(3, &current, &baseline);
        assert_eq!(warnings.len(), 5);
        assert!(warnings.iter().any(|w| w.contains("max_fn_bytes")));
        assert!(warnings.iter().any(|w| w.contains("compiler.ll\"")));
        assert!(warnings.iter().any(|w| w.contains("compiler.ll.cpk\"")));
        assert!(warnings.iter().any(|w| w.contains("peak_rss_bytes")));
        assert!(warnings.iter().any(|w| w.contains("total CPU")));
    }

    #[test]
    fn emit_stage_telemetry_writes_json_and_jsonl_without_touching_stage_json() {
        let dir = sys::TempDir::new("telemetry-emit-").unwrap();
        let build = dir.path().join("build/bootstrap");
        let stage_dir = build.join("stage3");
        fs::create_dir_all(&stage_dir).unwrap();
        let stage_json_path = stage_dir.join("stage.json");
        fs::write(&stage_json_path, "{\"status\":\"built\",\"inputs\":{}}\n").unwrap();
        fs::write(stage_dir.join("cinch"), b"12345").unwrap();
        fs::write(stage_dir.join("compiler.ll"), b"@g = global i64 0\ndefine i64 @f() {\n  ret i64 0\n}\n").unwrap();
        fs::write(stage_dir.join("base.cpk"), b"123").unwrap();
        fs::write(stage_dir.join("compiler.ll.cpk"), b"1234").unwrap();
        fs::write(stage_dir.join("compiler.shard0.o"), b"12").unwrap();
        let log = stage_dir.join("build.log");
        fs::write(&log, "").unwrap();

        let mut ctx = BootstrapContext::from_env();
        ctx.root = dir.path().to_path_buf();
        ctx.build = build.clone();
        let steps = vec![StepTelemetry {
            name: "emit_ir_with_interfaces".into(),
            argv0: "stage2/cinch".into(),
            wall_ms: 1200,
            user_cpu_ms: 900,
            sys_cpu_ms: 100,
            max_rss_bytes: 65536,
            exit_code: 0,
        }];
        ctx.emit_stage_telemetry(3, &stage_dir, 1250, &steps, true, 2, &log)
            .unwrap();

        assert_eq!(
            fs::read_to_string(&stage_json_path).unwrap(),
            "{\"status\":\"built\",\"inputs\":{}}\n"
        );
        let tele = read_json(&stage_dir.join("telemetry.json"));
        assert_eq!(tele.get_i64("schema"), Some(1));
        assert_eq!(tele.get_i64("stage"), Some(3));
        assert_eq!(
            tele.get("totals").and_then(|t| t.get_u64("user_cpu_ms")),
            Some(900)
        );
        assert_eq!(
            tele.get("artifacts_bytes")
                .and_then(|a| a.get_u64("compiler.shard0.o")),
            Some(2)
        );
        assert_eq!(
            tele.get("ir_stats").and_then(|i| i.get_u64("define_count")),
            Some(1)
        );
        let jsonl = fs::read_to_string(build.join("telemetry.jsonl")).unwrap();
        assert_eq!(jsonl.lines().count(), 1);
    }
}
