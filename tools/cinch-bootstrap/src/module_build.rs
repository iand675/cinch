//! Incremental per-module parallel compiler builder keyed by checked contracts,
//! ABI deltas, decoupled frontend/backend caches, and `CINCH_SHARED_CACHE`.
use crate::bootstrap::{self, BootstrapContext};
use crate::bootstrap_objects;
use crate::json::{self, Json};
use crate::pack_interfaces::{self, PackedInterfaces};
use crate::roots_merge;
use crate::sha256;
use crate::shard_ir::{self, ObjectCache};
use crate::shared_cache;
use crate::sys;
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread;
use std::time::Instant;

pub type Row = (String, String, Json);
const MAPS: [&str; 2] = ["constructors", "dictionaries"];
pub const SHARD_BYTES: u64 = 2 << 20;
pub const MODULE_CACHE_SCHEMA: usize = 6;

fn io<T>(r: std::io::Result<T>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

fn s(v: impl Into<String>) -> Json {
    Json::Str(v.into())
}

fn n(v: usize) -> Json {
    Json::Int(v as i128)
}

fn array(values: impl IntoIterator<Item = Json>) -> Json {
    Json::Array(values.into_iter().collect())
}

fn field<'a>(v: &'a Json, k: &str) -> Result<&'a Json, String> {
    v.get(k).ok_or_else(|| format!("missing field {k}"))
}

fn text(v: &Json) -> Result<&str, String> {
    v.as_str().ok_or_else(|| "expected JSON string".into())
}

fn list(v: &Json) -> Result<&Vec<Json>, String> {
    v.as_array().ok_or_else(|| "expected JSON array".into())
}

fn map(v: &Json) -> Result<&BTreeMap<String, Json>, String> {
    v.as_object().ok_or_else(|| "expected JSON object".into())
}

fn set(v: &mut Json, k: &str, val: Json) {
    if let Json::Object(m) = v {
        m.insert(k.to_string(), val);
    }
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn read_json_strict(p: &Path) -> Result<Json, String> {
    let raw = io(fs::read_to_string(p))?;
    json::parse(&raw).map_err(|e| format!("{}: {e}", p.display()))
}

fn write_json_atomic(p: &Path, doc: &Json) -> Result<(), String> {
    if let Some(parent) = p.parent() {
        io(fs::create_dir_all(parent))?;
    }
    let tmp = p.with_file_name(format!(
        "{}.{}.tmp",
        p.file_name().unwrap().to_string_lossy(),
        std::process::id()
    ));
    io(fs::write(&tmp, format!("{}\n", doc.to_pretty())))?;
    io(fs::rename(&tmp, p))
}

fn remove(p: &Path) -> Result<(), String> {
    match fs::remove_file(p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn capture_measured(
    argv: &[String],
    cwd: &Path,
    env: Option<&BTreeMap<String, String>>,
) -> Result<(i32, String, sys::ProcUsage), String> {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).current_dir(cwd);
    if let Some(e) = env {
        cmd.env_clear().envs(e);
    }
    let (usage, mut stdout, stderr) = sys::run_command_output_measured(&mut cmd)
        .map_err(|e| format!("spawn {}: {e}", argv[0]))?;
    stdout.extend_from_slice(&stderr);
    Ok((
        usage.exit_code,
        String::from_utf8_lossy(&stdout).into_owned(),
        usage,
    ))
}

fn merge_usage(acc: &mut sys::ProcUsage, u: &sys::ProcUsage) {
    acc.wall_ms = acc.wall_ms.saturating_add(u.wall_ms);
    acc.user_cpu_ms = acc.user_cpu_ms.saturating_add(u.user_cpu_ms);
    acc.sys_cpu_ms = acc.sys_cpu_ms.saturating_add(u.sys_cpu_ms);
    if u.max_rss_bytes > acc.max_rss_bytes {
        acc.max_rss_bytes = u.max_rss_bytes;
    }
}

#[derive(Clone)]
pub struct Graph {
    pub sources: BTreeMap<String, Vec<u8>>,
    pub imports: BTreeMap<String, Vec<String>>,
    pub order: Vec<String>,
    pub closure: BTreeMap<String, Vec<String>>,
}

pub fn module_graph(files: BTreeMap<String, Vec<u8>>) -> Result<Graph, String> {
    let sources: BTreeMap<_, _> = files
        .into_iter()
        .filter_map(|(k, v)| k.strip_suffix(".cinch").map(|n| (n.to_owned(), v)))
        .collect();
    let imports: BTreeMap<String, Vec<String>> = sources
        .iter()
        .map(|(name, data)| {
            let found: BTreeSet<_> = String::from_utf8_lossy(data)
                .lines()
                .filter(|l| !l.trim_start().starts_with("--"))
                .filter_map(|l| {
                    let mut w = l.split_whitespace();
                    if w.next() != Some("import") {
                        return None;
                    }
                    let dep = w.next()?;
                    if dep.as_bytes().first().is_some_and(|b| b.is_ascii_alphanumeric())
                        && dep
                            .chars()
                            .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '/' || c == '-')
                        && dep != name
                        && sources.contains_key(dep)
                    {
                        Some(dep.to_owned())
                    } else {
                        None
                    }
                })
                .collect();
            (name.clone(), found.into_iter().collect())
        })
        .collect();

    fn visit(
        name: &str,
        imports: &BTreeMap<String, Vec<String>>,
        state: &mut BTreeMap<String, u8>,
        order: &mut Vec<String>,
        stack: &mut Vec<String>,
    ) -> Result<(), String> {
        match state.get(name) {
            Some(2) => return Ok(()),
            Some(1) => {
                stack.push(name.into());
                return Err(format!("import cycle: {}", stack.join(" -> ")));
            }
            _ => {}
        }
        state.insert(name.into(), 1);
        stack.push(name.into());
        for d in &imports[name] {
            visit(d, imports, state, order, stack)?;
        }
        stack.pop();
        state.insert(name.into(), 2);
        order.push(name.into());
        Ok(())
    }

    let mut order = Vec::new();
    let mut state = BTreeMap::new();
    for name in sources.keys() {
        visit(name, &imports, &mut state, &mut order, &mut Vec::new())?;
    }
    let mut closure: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for name in &order {
        let mut found = BTreeSet::new();
        for dep in &imports[name] {
            found.insert(dep.clone());
            found.extend(closure[dep].iter().cloned());
        }
        closure.insert(
            name.clone(),
            order
                .iter()
                .filter(|n| found.contains(*n))
                .cloned()
                .collect(),
        );
    }
    Ok(Graph {
        sources,
        imports,
        order,
        closure,
    })
}

/// Compute each module's remaining critical-path weight in source bytes:
/// `weight(m) = bytes(m) + max_{d in direct_dependents(m)} weight(d)`.
/// Scheduling ready modules highest-weight-first (LPT) prioritizes modules
/// that unblock the longest downstream chains.
pub fn critical_path_weights(graph: &Graph) -> BTreeMap<String, u64> {
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (module, deps) in &graph.imports {
        if module == "Main" {
            continue;
        }
        for dep in deps {
            dependents
                .entry(dep.as_str())
                .or_default()
                .push(module.as_str());
        }
    }
    let mut weights: BTreeMap<String, u64> = BTreeMap::new();
    for name in graph.order.iter().rev() {
        if name == "Main" {
            continue;
        }
        let own = graph
            .sources
            .get(name)
            .map(|b| b.len() as u64)
            .unwrap_or(0);
        let downstream = dependents
            .get(name.as_str())
            .into_iter()
            .flatten()
            .filter_map(|dep| weights.get(*dep).copied())
            .max()
            .unwrap_or(0);
        weights.insert(name.clone(), own.saturating_add(downstream));
    }
    weights
}

pub fn fnv_decimal(data: &[u8]) -> String {
    data.iter()
        .fold(0xcbf29ce484222325u64, |v, b| {
            (v ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        })
        .to_string()
}

fn hash(value: &Json) -> String {
    sha256::digest(value.to_canonical().as_bytes())
}

/// Normalize extra clang flags (such as `-fprofile-use=<path>`) into a stable
/// cache key component. Returns `None` if the flags are non-cacheable (e.g.
/// `-fprofile-generate`).
pub fn flags_cache_key(clang_flags: &[String]) -> Result<Option<String>, String> {
    if clang_flags.is_empty() {
        return Ok(Some(String::new()));
    }
    if !ObjectCache::admits(clang_flags) {
        return Ok(None);
    }
    let mut parts = Vec::with_capacity(clang_flags.len());
    for flag in clang_flags {
        if let Some(p) = flag
            .strip_prefix("-fprofile-use=")
            .or_else(|| flag.strip_prefix("-fprofile-instr-use="))
        {
            let h = sha256::file_hash(Path::new(p))
                .map_err(|e| format!("hash profile {p}: {e}"))?;
            parts.push(format!("-fprofile-use-sha256={h}"));
        } else {
            parts.push(flag.clone());
        }
    }
    Ok(Some(sha256::digest(parts.join("\0").as_bytes())))
}

/// Short backend identifier keyed on `(opt, clang_toolchain, flags_key)`.
/// Returns `None` when the backend flags are uncacheable (e.g. `-fprofile-generate`).
fn compute_backend_key(
    opt: usize,
    clang_toolchain: &str,
    flags_key: Option<&str>,
) -> Option<String> {
    let fk = flags_key?;
    let digest = hash(&array([n(opt), s(clang_toolchain), s(fk)]));
    Some(digest[..16].to_string())
}

#[derive(Clone)]
pub struct Base {
    pub runtime: PathBuf,
    pub object: PathBuf,
    pub object_sha: String,
    pub interface_package: PathBuf,
    pub interface_package_sha: String,
    pub target: String,
    pub manifest: Json,
    pub rows: BTreeMap<String, Row>,
    pub identity: String,
    pub stub: PathBuf,
    pub stub_sha: String,
    pub stub_fnv: String,
}

impl Base {
    pub fn from_provider(
        p: &bootstrap::ProviderInfo,
        out: &Path,
        clang: &str,
    ) -> Result<Self, String> {
        io(fs::create_dir_all(out))?;
        let bytes = io(fs::read(&p.interface_package))?;
        let mut package = PackedInterfaces::parse(&bytes)?;
        let manifest = package.full_metadata()?;
        let rows = package
            .documents()?
            .into_iter()
            .map(|r| (r.0.clone(), r))
            .collect();
        let target = text(field(&p.configuration, "target")?)?.to_owned();
        let object_sha = text(field(&p.configuration, "object_sha256")?)?.to_owned();
        let meta_sha = text(field(&p.configuration, "metadata_sha256")?)?.to_owned();
        let identity = hash(&array([s(&object_sha), s(&meta_sha)]));
        let target_tag = &sha256::digest(target.as_bytes())[..12];
        let stub = out.join(format!("provider-stub-{target_tag}.o"));
        if !stub.is_file() {
            let ll = out.join(format!("provider-stub-{target_tag}.ll"));
            io(fs::write(&ll, format!("target triple = \"{target}\"\n")))?;
            let (code, log, _) = capture_measured(
                &[
                    clang.into(),
                    "-target".into(),
                    target.clone(),
                    "-Wno-override-module".into(),
                    "-c".into(),
                    path_str(&ll),
                    "-o".into(),
                    path_str(&stub),
                ],
                out,
                None,
            )?;
            if code != 0 {
                return Err(format!("provider stub: {log}"));
            }
        }
        Ok(Self {
            runtime: p.runtime.clone(),
            object: p.object.clone(),
            object_sha,
            interface_package: p.interface_package.clone(),
            interface_package_sha: meta_sha,
            target,
            manifest,
            rows,
            identity,
            stub_sha: io(sha256::file_hash(&stub))?,
            stub_fnv: fnv_decimal(&io(fs::read(&stub))?),
            stub,
        })
    }

    pub fn from_files(
        target: &str,
        interface_package: &Path,
        object: &Path,
        runtime: &Path,
        out: &Path,
        clang: &str,
    ) -> Result<Self, String> {
        io(fs::create_dir_all(out))?;
        let bytes = io(fs::read(interface_package))?;
        let mut package = PackedInterfaces::parse(&bytes)?;
        let manifest = package.full_metadata()?;
        let rows = package
            .documents()?
            .into_iter()
            .map(|r| (r.0.clone(), r))
            .collect();
        let object_sha = io(sha256::file_hash(object))?;
        let meta_sha = io(sha256::file_hash(interface_package))?;
        let identity = hash(&array([s(&object_sha), s(&meta_sha), s(target)]));
        let target_tag = &sha256::digest(target.as_bytes())[..12];
        let stub = out.join(format!("provider-stub-{target_tag}.o"));
        if !stub.is_file() {
            let ll = out.join(format!("provider-stub-{target_tag}.ll"));
            io(fs::write(&ll, format!("target triple = \"{target}\"\n")))?;
            let (code, log, _) = capture_measured(
                &[
                    clang.into(),
                    "-target".into(),
                    target.into(),
                    "-Wno-override-module".into(),
                    "-c".into(),
                    path_str(&ll),
                    "-o".into(),
                    path_str(&stub),
                ],
                out,
                None,
            )?;
            if code != 0 {
                return Err(format!("provider stub: {log}"));
            }
        }
        Ok(Self {
            runtime: runtime.to_path_buf(),
            object: object.to_path_buf(),
            object_sha,
            interface_package: interface_package.to_path_buf(),
            interface_package_sha: meta_sha,
            target: target.to_owned(),
            manifest,
            rows,
            identity,
            stub_sha: io(sha256::file_hash(&stub))?,
            stub_fnv: fnv_decimal(&io(fs::read(&stub))?),
            stub,
        })
    }
}

pub fn merge_manifest(
    base: &Json,
    deltas: &[Json],
    rows: &BTreeMap<String, Row>,
    stub_fnv: &str,
) -> Result<Json, String> {
    let mut merged = base.clone();
    let mut families = list(field(base, "method_families")?)?.clone();
    for delta in deltas {
        for name in ["units"] {
            merged
                .as_object_mut()
                .unwrap()
                .get_mut(name)
                .ok_or("missing units")?
                .as_array_mut()
                .ok_or("invalid units")?
                .extend(list(field(delta, name)?)?.iter().cloned());
        }
        for name in MAPS {
            merged
                .as_object_mut()
                .unwrap()
                .get_mut(name)
                .ok_or("missing ABI map")?
                .as_object_mut()
                .ok_or("invalid ABI map")?
                .extend(map(field(delta, name)?)?.clone());
        }
        let new = list(field(delta, "method_families")?)?;
        families.retain(|old| !new.iter().any(|r| r.get("class") == old.get("class")));
        families.splice(0..0, new.iter().cloned());
        let module = text(field(delta, "module")?)?;
        merged
            .as_object_mut()
            .unwrap()
            .get_mut("interfaces")
            .ok_or("missing interfaces")?
            .as_array_mut()
            .ok_or("invalid interfaces")?
            .insert(
                0,
                json::obj([
                    ("module", s(module)),
                    ("iface_hash", field(delta, "iface_hash")?.clone()),
                    (
                        "interface",
                        rows.get(module)
                            .ok_or("missing interface row")?
                            .2
                            .clone(),
                    ),
                ]),
            );
    }
    set(&mut merged, "method_families", array(families));
    set(&mut merged, "self_describing", Json::Bool(true));
    set(&mut merged, "object_content_hash", s(stub_fnv));
    Ok(merged)
}

pub fn delta_of(
    module: &str,
    identity: &str,
    produced: &Json,
    provider: &Json,
) -> Result<Json, String> {
    let facts = field(produced, "facts")?;
    let mut delta = json::obj([
        ("module", s(module)),
        ("iface_hash", s(identity)),
        ("units", field(produced, "units")?.clone()),
    ]);
    for name in MAPS {
        let previous = map(field(provider, name)?)?;
        let added = facts
            .get(name)
            .and_then(Json::as_object)
            .into_iter()
            .flat_map(|m| m.iter())
            .filter(|(k, v)| previous.get(*k) != Some(*v))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        set(&mut delta, name, Json::Object(added));
    }
    let known = list(field(provider, "method_families")?)?;
    set(
        &mut delta,
        "method_families",
        array(
            facts
                .get("method_families")
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .filter(|v| !known.contains(v))
                .cloned(),
        ),
    );
    Ok(delta)
}

/// Compute `delta` directly against `base_manifest` and upstream `dep_deltas`
/// without cloning or merging the full 20k-unit base manifest JSON.
fn delta_of_from_layers(
    module: &str,
    identity: &str,
    produced: &Json,
    base_manifest: &Json,
    dep_deltas: &[&Json],
) -> Result<Json, String> {
    let facts = field(produced, "facts")?;
    let mut delta = json::obj([
        ("module", s(module)),
        ("iface_hash", s(identity)),
        ("units", field(produced, "units")?.clone()),
    ]);
    for name in MAPS {
        let base_map = map(field(base_manifest, name)?)?;
        let added = facts
            .get(name)
            .and_then(Json::as_object)
            .into_iter()
            .flat_map(|m| m.iter())
            .filter(|(k, v)| {
                let prev = dep_deltas
                    .iter()
                    .rev()
                    .find_map(|d| d.get(name).and_then(Json::as_object).and_then(|m| m.get(*k)))
                    .or_else(|| base_map.get(*k));
                prev != Some(*v)
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        set(&mut delta, name, Json::Object(added));
    }
    let mut known = list(field(base_manifest, "method_families")?)?.clone();
    for dep in dep_deltas {
        let new = list(field(dep, "method_families")?)?;
        if !new.is_empty() {
            known.retain(|old| !new.iter().any(|r| r.get("class") == old.get("class")));
            known.splice(0..0, new.iter().cloned());
        }
    }
    set(
        &mut delta,
        "method_families",
        array(
            facts
                .get("method_families")
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .filter(|v| !known.contains(v))
                .cloned(),
        ),
    );
    Ok(delta)
}

struct ServeWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    started: Instant,
}

impl ServeWorker {
    fn spawn(config: &Config, objects_config: &Path) -> Result<Option<Self>, String> {
        let mut cmd = Command::new(&config.compiler);
        cmd.arg("--serve-object");
        if let Some(ref triple) = config.target_triple {
            cmd.args(["--target", triple]);
        }
        cmd.args([
            "--interfaces",
            &path_str(&config.base.interface_package),
            "--objects",
            &path_str(objects_config),
        ]);
        cmd.current_dir(&config.out)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in &config.env {
            cmd.env(k, v);
        }
        // Prevent `N x N` nested thread-pool oversubscription and `cinch_mark_mt`
        // atomic marking overhead across parallel `module_build` workers unless
        // `CINCH_THREADS` was explicitly requested.
        if std::env::var_os("CINCH_THREADS").is_none()
            && !config.env.contains_key("CINCH_THREADS")
        {
            cmd.env("CINCH_THREADS", "1");
        }
        let started = Instant::now();
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => return Ok(None),
        };
        let stdin = match child.stdin.take() {
            Some(s) => s,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
        };
        let stdout_pipe = match child.stdout.take() {
            Some(s) => s,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
        };
        let mut stdout = BufReader::new(stdout_pipe);
        let mut line = String::new();
        match stdout.read_line(&mut line) {
            Ok(n) if n > 0 && line.trim() == "ready" => Ok(Some(Self {
                child,
                stdin,
                stdout,
                started,
            })),
            _ => {
                drop(stdin);
                let _ = child.kill();
                let _ = child.wait();
                Ok(None)
            }
        }
    }

    fn run_request(&mut self, request_json: &[u8]) -> Result<i32, String> {
        self.stdin
            .write_all(request_json)
            .and_then(|_| self.stdin.write_all(b"\n"))
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("serve-object write failed: {e}"))?;
        let mut reply = String::new();
        let n = self
            .stdout
            .read_line(&mut reply)
            .map_err(|e| format!("serve-object read failed: {e}"))?;
        if n == 0 {
            return Err("serve-object worker exited unexpectedly".into());
        }
        let doc = json::parse(&reply).map_err(|e| format!("serve-object bad reply: {e}"))?;
        let status = doc
            .get("status")
            .and_then(|v| match v {
                Json::Int(i) => Some(*i as i32),
                _ => None,
            })
            .ok_or_else(|| format!("serve-object reply missing status: {}", reply.trim()))?;
        Ok(status)
    }

    fn shutdown(mut self) -> sys::ProcUsage {
        let _ = self.stdin.write_all(b"quit\n");
        let _ = self.stdin.flush();
        drop(self.stdin);
        drop(self.stdout);
        sys::wait_child_measured(self.child, self.started).unwrap_or_default()
    }
}

struct ServePoolState {
    supported: Option<bool>,
    idle: Vec<ServeWorker>,
    reaped_usage: sys::ProcUsage,
}

struct ServeObjectPool {
    config: Arc<Config>,
    objects_config: PathBuf,
    state: Mutex<ServePoolState>,
}

impl ServeObjectPool {
    fn new(config: Arc<Config>) -> Result<Arc<Self>, String> {
        let disabled = std::env::var("CINCH_SERVE_OBJECT")
            .ok()
            .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
        let objects_config = config.out.join("serve-base-objects.json");
        if !disabled {
            write_json_atomic(
                &objects_config,
                &json::obj([
                    ("schema", n(1)),
                    ("target", s(&config.base.target)),
                    ("object", s(path_str(&config.base.object))),
                    ("metadata", s(path_str(&config.base.interface_package))),
                    ("object_sha256", s(&config.base.object_sha)),
                    ("metadata_sha256", s(&config.base.interface_package_sha)),
                ]),
            )?;
        }
        Ok(Arc::new(Self {
            config,
            objects_config,
            state: Mutex::new(ServePoolState {
                supported: if disabled { Some(false) } else { None },
                idle: Vec::new(),
                reaped_usage: sys::ProcUsage::default(),
            }),
        }))
    }

    fn checkout(&self) -> Result<Option<ServeWorker>, String> {
        let need_spawn = {
            let mut st = self.state.lock().map_err(|e| e.to_string())?;
            if st.supported == Some(false) {
                return Ok(None);
            }
            if let Some(worker) = st.idle.pop() {
                return Ok(Some(worker));
            }
            if st.supported.is_none() {
                // Probe once under lock so parallel threads don't all probe an N-1 compiler.
                let probed = ServeWorker::spawn(&self.config, &self.objects_config)?;
                if probed.is_some() {
                    st.supported = Some(true);
                    return Ok(probed);
                } else {
                    st.supported = Some(false);
                    return Ok(None);
                }
            }
            true
        };
        if need_spawn {
            ServeWorker::spawn(&self.config, &self.objects_config)
        } else {
            Ok(None)
        }
    }

    fn checkin(&self, worker: ServeWorker) {
        if let Ok(mut st) = self.state.lock() {
            st.idle.push(worker);
        } else {
            let _ = worker.shutdown();
        }
    }

    fn record_dead(&self, worker: ServeWorker) {
        let u = worker.shutdown();
        if let Ok(mut st) = self.state.lock() {
            merge_usage(&mut st.reaped_usage, &u);
        }
    }

    fn shutdown(&self) -> sys::ProcUsage {
        let (workers, mut usage) = match self.state.lock() {
            Ok(mut st) => {
                let ws = std::mem::take(&mut st.idle);
                let u = std::mem::take(&mut st.reaped_usage);
                (ws, u)
            }
            Err(_) => return sys::ProcUsage::default(),
        };
        for w in workers {
            let u = w.shutdown();
            merge_usage(&mut usage, &u);
        }
        usage
    }
}

fn layer(module: &str, file: &Path) -> Result<(Row, Json), String> {
    let bytes = io(fs::read(file))?;
    let mut p = PackedInterfaces::parse(&bytes)?;
    let mut docs = p.documents()?;
    if docs.len() != 1 || docs[0].0 != module {
        return Err(format!(
            "{module}: packed module layer must contain only its own contract"
        ));
    }
    Ok((docs.remove(0), p.metadata()?))
}

#[derive(Clone)]
struct Config {
    out: PathBuf,
    compiler: PathBuf,
    compiler_id: String,
    clang: String,
    clang_toolchain: String,
    clang_flags: Vec<String>,
    flags_key: Option<String>,
    backend_key: Option<String>,
    opt: usize,
    keep: bool,
    publish_interfaces: bool,
    env: BTreeMap<String, String>,
    base: Base,
    graph: Graph,
    shared_module_cache: Option<PathBuf>,
    prebuilt: Option<StageModules>,
    compare_modules: Option<BTreeMap<String, (String, String)>>,
    compare_main_ir: Option<String>,
    target_triple: Option<String>,
    skip_link: bool,
    link_flags: Vec<String>,
}

#[derive(Clone)]
struct Built {
    key: String,
    delta: Json,
    row: Row,
    ir_sha256: String,
    layer_sha256: String,
    objects: Vec<PathBuf>,
    shards: Vec<PathBuf>,
    cache_entries: Vec<String>,
    reused: bool,
    shared_hit: bool,
    external_dir: Option<PathBuf>,
    seconds: f64,
    usage: sys::ProcUsage,
}

fn merge_manifest_refs(
    base: &Json,
    deltas: &[&Json],
    rows: &BTreeMap<&str, &Row>,
    stub_fnv: &str,
) -> Result<Json, String> {
    let mut merged = base.clone();
    let mut families = list(field(base, "method_families")?)?.clone();
    for delta in deltas {
        for name in ["units"] {
            merged
                .as_object_mut()
                .unwrap()
                .get_mut(name)
                .ok_or("missing units")?
                .as_array_mut()
                .ok_or("invalid units")?
                .extend(list(field(delta, name)?)?.iter().cloned());
        }
        for name in MAPS {
            merged
                .as_object_mut()
                .unwrap()
                .get_mut(name)
                .ok_or("missing ABI map")?
                .as_object_mut()
                .ok_or("invalid ABI map")?
                .extend(map(field(delta, name)?)?.clone());
        }
        let new = list(field(delta, "method_families")?)?;
        families.retain(|old| !new.iter().any(|r| r.get("class") == old.get("class")));
        families.splice(0..0, new.iter().cloned());
        let module = text(field(delta, "module")?)?;
        merged
            .as_object_mut()
            .unwrap()
            .get_mut("interfaces")
            .ok_or("missing interfaces")?
            .as_array_mut()
            .ok_or("invalid interfaces")?
            .insert(
                0,
                json::obj([
                    ("module", s(module)),
                    ("iface_hash", field(delta, "iface_hash")?.clone()),
                    (
                        "interface",
                        rows.get(module)
                            .ok_or("missing interface row")?
                            .2
                            .clone(),
                    ),
                ]),
            );
    }
    set(&mut merged, "method_families", array(families));
    set(&mut merged, "self_describing", Json::Bool(true));
    set(&mut merged, "object_content_hash", s(stub_fnv));
    Ok(merged)
}

fn provider(
    config: &Config,
    directory: &Path,
    dependencies: &[String],
    built: &BTreeMap<String, Arc<Built>>,
) -> Result<Json, String> {
    let mut rows: BTreeMap<&str, &Row> = config
        .base
        .rows
        .iter()
        .map(|(k, v)| (k.as_str(), v))
        .collect();
    let mut deltas: Vec<&Json> = Vec::with_capacity(dependencies.len());
    for name in dependencies {
        let b = &built[name];
        rows.insert(name.as_str(), &b.row);
        deltas.push(&b.delta);
    }
    let merged = merge_manifest_refs(&config.base.manifest, &deltas, &rows, &config.base.stub_fnv)?;
    let row_refs: Vec<(&str, &str, &Json)> = rows
        .values()
        .map(|(n, d, doc)| (n.as_str(), d.as_str(), doc))
        .collect();
    let manifest = directory.join("provider.cpk");
    pack_interfaces::publish(
        &manifest,
        &pack_interfaces::pack_refs(&row_refs, Some(&merged))?,
    )?;
    write_json_atomic(
        &directory.join("objects.json"),
        &json::obj([
            ("schema", n(1)),
            ("target", s(&config.base.target)),
            ("object", s(path_str(&config.base.stub))),
            ("metadata", s(path_str(&manifest))),
            ("object_sha256", s(&config.base.stub_sha)),
            ("metadata_sha256", s(io(sha256::file_hash(&manifest))?)),
        ]),
    )?;
    Ok(merged)
}

/// Frontend cache key: depends ONLY on compiler binary, base library, module
/// source, requested roots, and dependency interface contracts/deltas — NOT on
/// `-O` level, clang toolchain, or PGO flags.
fn frontend_key(
    config: &Config,
    module: &str,
    roots: &[Json],
    built: &BTreeMap<String, Arc<Built>>,
) -> Json {
    let mut items = vec![
        n(MODULE_CACHE_SCHEMA),
        s(&config.compiler_id),
        s(&config.base.identity),
        s(sha256::digest(&config.graph.sources[module])),
        array(roots.iter().cloned()),
        array(config.graph.closure[module].iter().map(|dep| {
            array([
                s(dep),
                built[dep].delta.get("iface_hash").unwrap().clone(),
                s(hash(&built[dep].delta)),
            ])
        })),
    ];
    if let Some(ref triple) = config.target_triple {
        items.push(s(triple));
    }
    array(items)
}

fn objects_subdir_name(backend_key: Option<&str>) -> String {
    match backend_key {
        Some(bk) => format!("objects.{bk}"),
        None => "objects.uncached".into(),
    }
}

fn objects_list_filename(backend_key: &str) -> String {
    format!("objects.{backend_key}.list.json")
}

fn shared_objects_filename(backend_key: &str) -> String {
    format!("objects.{backend_key}.json")
}

fn slice_ir_for_backend(
    module: &str,
    ir: &Path,
    directory: &Path,
    backend_key: Option<&str>,
) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
    let count = io(fs::metadata(ir))?.len().div_ceil(SHARD_BYTES).max(1) as usize;
    let home = directory.join(objects_subdir_name(backend_key));
    if home.exists() {
        io(fs::remove_dir_all(&home))?;
    }
    io(fs::create_dir_all(&home))?;
    let shards = if count == 1 {
        vec![ir.to_path_buf()]
    } else {
        let tag = format!("m{}", &sha256::digest(module.as_bytes())[..12]);
        shard_ir::write_shards(ir, &home, count + 1, "unit", true, Some(&tag))?
    };
    let objects = shards
        .iter()
        .enumerate()
        .map(|(i, _)| home.join(format!("unit.shard{i}.o")))
        .collect();
    Ok((shards, objects))
}

fn module_dir_name(module: &str) -> String {
    module.replace('/', "__")
}

/// Try to restore a module from `<shared_module_cache>/<module>/<frontend_key>/`.
///
/// - If `backend_key` is `Some` and `objects.<bk>.json` (or legacy `objects.json`)
///   resolves completely in `object_cache_dir`, hardlinks the `.o` files (0 frontend, 0 clang).
/// - Otherwise, if `unit.ll` is present, restores `unit.ll` + `layer.cpk` + `delta.json`
///   and slices `unit.ll` so clang runs through `ObjectCache` with 0 frontend work!
fn try_restore_shared_module(
    shared_root: &Path,
    object_cache_dir: &Path,
    module: &str,
    key: &str,
    backend_key: Option<&str>,
    local_dir: &Path,
) -> Option<Built> {
    let entry_dir = shared_root.join(module_dir_name(module)).join(key);
    let src_cpk = entry_dir.join("layer.cpk");
    let src_delta = entry_dir.join("delta.json");
    let src_ir_sha = entry_dir.join("ir.sha256");
    if !src_cpk.is_file() || !src_delta.is_file() || !src_ir_sha.is_file() {
        return None;
    }
    let ir_sha256 = fs::read_to_string(&src_ir_sha).ok()?.trim().to_string();
    let delta = read_json_strict(&src_delta).ok()?;

    // 1. Try full hit (frontend + backend `.o`s in ObjectCache).
    if let Some(bk) = backend_key {
        let candidate_objs = [
            entry_dir.join(shared_objects_filename(bk)),
            entry_dir.join("objects.json"),
        ];
        for src_objs in candidate_objs {
            if !src_objs.is_file() {
                continue;
            }
            let obj_names: Option<Vec<String>> = read_json_strict(&src_objs)
                .ok()
                .and_then(|j| list(&j).ok().cloned())
                .and_then(|arr| {
                    arr.into_iter()
                        .map(|v| text(&v).ok().map(str::to_owned))
                        .collect()
                });
            let Some(obj_names) = obj_names else {
                continue;
            };
            if obj_names.is_empty()
                || !obj_names
                    .iter()
                    .all(|name| object_cache_dir.join(name).is_file())
            {
                continue;
            }
            let local_cpk = local_dir.join("layer.cpk");
            let local_delta = local_dir.join("delta.json");
            let local_ir_sha = local_dir.join("ir.sha256");
            let local_objs_dir = local_dir.join(objects_subdir_name(Some(bk)));
            fs::create_dir_all(&local_objs_dir).ok()?;
            fs::copy(&src_cpk, &local_cpk).ok()?;
            fs::copy(&src_delta, &local_delta).ok()?;
            fs::write(&local_ir_sha, format!("{ir_sha256}\n")).ok()?;
            let src_ir = entry_dir.join("unit.ll");
            if src_ir.is_file() {
                let _ = fs::copy(&src_ir, local_dir.join("unit.ll"));
            }
            let mut objects = Vec::with_capacity(obj_names.len());
            for (i, cache_name) in obj_names.iter().enumerate() {
                let src_o = object_cache_dir.join(cache_name);
                let dst_o = local_objs_dir.join(format!("unit.shard{i}.o"));
                let _ = fs::remove_file(&dst_o);
                if fs::hard_link(&src_o, &dst_o).is_err() && fs::copy(&src_o, &dst_o).is_err() {
                    return None;
                }
                shared_cache::touch_mtime(&src_o);
                objects.push(dst_o);
            }
            shared_cache::touch_mtime(&src_objs);
            let row = layer(module, &local_cpk).ok()?.0;
            let layer_sha256 = sha256::file_hash(&local_cpk).ok()?;
            write_json_atomic(
                &local_dir.join(objects_list_filename(bk)),
                &array(objects.iter().map(|p| s(path_str(p)))),
            )
            .ok()?;
            fs::write(local_dir.join("key"), key).ok()?;
            return Some(Built {
                key: key.to_string(),
                delta,
                row,
                ir_sha256,
                layer_sha256,
                objects,
                shards: Vec::new(),
                cache_entries: obj_names,
                reused: true,
                shared_hit: true,
                external_dir: None,
                seconds: 0.0,
                usage: sys::ProcUsage::default(),
            });
        }
    }

    // 2. Try frontend-only hit (`unit.ll` present -> skip Cinch frontend, run clang via ObjectCache).
    let src_ir = entry_dir.join("unit.ll");
    if !src_ir.is_file() {
        return None;
    }
    let local_cpk = local_dir.join("layer.cpk");
    let local_delta = local_dir.join("delta.json");
    let local_ir_sha = local_dir.join("ir.sha256");
    let local_ir = local_dir.join("unit.ll");
    fs::copy(&src_cpk, &local_cpk).ok()?;
    fs::copy(&src_delta, &local_delta).ok()?;
    fs::copy(&src_ir, &local_ir).ok()?;
    fs::write(&local_ir_sha, format!("{ir_sha256}\n")).ok()?;
    shared_cache::touch_mtime(&src_ir);
    let row = layer(module, &local_cpk).ok()?.0;
    let layer_sha256 = sha256::file_hash(&local_cpk).ok()?;
    let (shards, objects) = slice_ir_for_backend(module, &local_ir, local_dir, backend_key).ok()?;
    fs::write(local_dir.join("key"), key).ok()?;
    Some(Built {
        key: key.to_string(),
        delta,
        row,
        ir_sha256,
        layer_sha256,
        objects,
        shards,
        cache_entries: Vec::new(),
        reused: true,
        shared_hit: true,
        external_dir: None,
        seconds: 0.0,
        usage: sys::ProcUsage::default(),
    })
}

/// Publish frontend artifacts (`layer.cpk`, `delta.json`, `ir.sha256`, `unit.ll`)
/// into `<shared_root>/<module>/<frontend_key>/`.
fn publish_shared_frontend(shared_root: &Path, module: &str, local_dir: &Path, built: &Built) {
    let dst = shared_root.join(module_dir_name(module)).join(&built.key);
    if dst.join("unit.ll").is_file() && dst.join("layer.cpk").is_file() {
        return;
    }
    let Some(parent) = dst.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp = parent.join(format!("{}.{}.publishing", built.key, std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    if fs::create_dir_all(&tmp).is_err() {
        return;
    }
    let ok = fs::copy(local_dir.join("layer.cpk"), tmp.join("layer.cpk")).is_ok()
        && fs::copy(local_dir.join("delta.json"), tmp.join("delta.json")).is_ok()
        && fs::copy(local_dir.join("unit.ll"), tmp.join("unit.ll")).is_ok()
        && fs::write(tmp.join("ir.sha256"), format!("{}\n", built.ir_sha256)).is_ok();
    if !ok {
        let _ = fs::remove_dir_all(&tmp);
        return;
    }
    if fs::rename(&tmp, &dst).is_err() {
        // Another worker may have raced and created `dst`; clean up our temp dir.
        let _ = fs::remove_dir_all(&tmp);
    }
}

/// Record compiled `ObjectCache` entry names for `backend_key` inside the shared
/// frontend cache directory `<shared_root>/<module>/<frontend_key>/`.
fn publish_shared_backend_objects(
    shared_root: &Path,
    module: &str,
    local_dir: &Path,
    built: &Built,
    backend_key: &str,
) {
    if built.cache_entries.is_empty() {
        return;
    }
    publish_shared_frontend(shared_root, module, local_dir, built);
    let dst = shared_root.join(module_dir_name(module)).join(&built.key);
    if !dst.is_dir() {
        return;
    }
    let _ = write_json_atomic(
        &dst.join(shared_objects_filename(backend_key)),
        &array(built.cache_entries.iter().map(s)),
    );
}

enum Front {
    Ready(Built),
    /// The module's package, published although its code requests library
    /// roots; the diagnostics name them.
    Partial(Built, String),
    Refused(String),
}

/// The compiler's status for a module that checked and published its
/// package but calls library variants the library object lacks
/// (`pipeline-roots-requested`).
const ROOTS_REQUESTED: i32 = 8;

fn requested_diagnostics(directory: &Path, code: i32) -> Option<String> {
    (code == ROOTS_REQUESTED).then(|| {
        fs::read_to_string(directory.join("unit.ll.diagnostics")).unwrap_or_default()
    })
}

// The checked link manifest selects the actual objects, even when the stage
// retains several PGO variants. Never label those objects with local flags.
#[derive(Clone)]
struct StageModules {
    stage: PathBuf,
    main_ir: String,
    digests: BTreeMap<String, (String, String)>,
    objects: BTreeMap<String, Vec<PathBuf>>,
}

impl StageModules {
    fn load(stage: &Path) -> Result<Self, String> {
        let manifest = stage.join("modules.json");
        let receipt = read_json_strict(&stage.join("stage.json"))?;
        let expected = text(field(field(&receipt, "artifacts")?, "modules.json")?)?;
        if io(sha256::file_hash(&manifest))? != expected {
            return Err("prebuilt modules.json differs from its stage receipt".into());
        }
        let (main_ir, digests) = read_modules_manifest(&manifest)?;
        let link = read_json_strict(&stage.join("link-objects.json"))?;
        let mut objects = BTreeMap::<String, Vec<PathBuf>>::new();
        for entry in list(field(&link, "objects")?)? {
            let path = Path::new(text(entry)?);
            let Some(name) = path.strip_prefix("modules").ok()
                .and_then(|p| p.iter().next()).and_then(|s| s.to_str()) else {
                return Err(format!("invalid prebuilt object path: {}", path.display()));
            };
            if name == "Main" { continue; }
            let object = io(stage.join(path).canonicalize())?;
            if !object.starts_with(stage.join("modules").join(name)) || !object.is_file() {
                return Err(format!("invalid prebuilt object: {}", object.display()));
            }
            objects.entry(name.to_owned()).or_default().push(object);
        }
        Ok(Self { stage: stage.to_owned(), main_ir, digests, objects })
    }

    fn objects_for_ir(&self, module: &str, ir: &str) -> Option<&Vec<PathBuf>> {
        let (expected, _) = self.digests.get(module)?;
        if ir != expected { return None; }
        self.objects.get(&module_dir_name(module))
    }

    fn lookup(&self, module: &str, key: &str) -> Result<Option<Built>, String> {
        let name = module_dir_name(module);
        let dir = self.stage.join("modules").join(&name);
        let Some((ir, digest)) = self.digests.get(module) else { return Ok(None) };
        if fs::read_to_string(dir.join("key")).ok().as_deref() != Some(key) {
            return Ok(None);
        }
        let Some(objects) = self.objects.get(&name) else { return Ok(None) };
        let packed = dir.join("layer.cpk");
        if io(sha256::file_hash(&packed))? != *digest {
            return Err(format!("{module}: prebuilt interface differs from its stage manifest"));
        }
        Ok(Some(Built {
            key: key.to_owned(),
            delta: read_json_strict(&dir.join("delta.json"))?,
            row: layer(module, &packed)?.0,
            ir_sha256: ir.clone(),
            layer_sha256: digest.clone(),
            objects: objects.clone(),
            shards: Vec::new(),
            cache_entries: Vec::new(),
            reused: true,
            shared_hit: false,
            external_dir: Some(dir),
            seconds: 0.0,
            usage: sys::ProcUsage::default(),
        }))
    }
}

fn build_one(
    config: &Config,
    cache_dir: &Path,
    serve_pool: &ServeObjectPool,
    module: &str,
    roots: &[Json],
    built: &BTreeMap<String, Arc<Built>>,
) -> Result<Front, String> {
    let directory = config.out.join("modules").join(module_dir_name(module));
    io(fs::create_dir_all(&directory))?;
    let key = hash(&frontend_key(config, module, roots, built));
    if let Some(stage) = &config.prebuilt {
        if let Some(hit) = stage.lookup(module, &key)? {
            return Ok(Front::Ready(hit));
        }
    }
    let stamp = directory.join("key");
    let packed = directory.join("layer.cpk");
    let saved = directory.join("delta.json");
    let ir_sha_file = directory.join("ir.sha256");
    let local_ir = directory.join("unit.ll");
    let bk = config.backend_key.as_deref();

    // 1. Check local workspace cache (full hit first, then frontend-only hit).
    if fs::read_to_string(&stamp).ok().as_deref() == Some(&key)
        && packed.is_file()
        && saved.is_file()
        && ir_sha_file.is_file()
    {
        if let Some(bk_str) = bk {
            let listed = directory.join(objects_list_filename(bk_str));
            if listed.is_file() {
                if let Ok(parsed) = read_json_strict(&listed) {
                    if let Ok(arr) = list(&parsed) {
                        if let Ok(objects) = arr
                            .iter()
                            .map(|j| text(j).map(PathBuf::from))
                            .collect::<Result<Vec<_>, String>>()
                        {
                            if !objects.is_empty() && objects.iter().all(|p| p.is_file()) {
                                let ir_sha256 =
                                    io(fs::read_to_string(&ir_sha_file))?.trim().to_string();
                                let layer_sha256 = io(sha256::file_hash(&packed))?;
                                return Ok(Front::Ready(Built {
                                    key,
                                    delta: read_json_strict(&saved)?,
                                    row: layer(module, &packed)?.0,
                                    ir_sha256,
                                    layer_sha256,
                                    objects,
                                    shards: Vec::new(),
                                    cache_entries: Vec::new(),
                                    reused: true,
                                    shared_hit: false,
                                    external_dir: None,
                                    seconds: 0.0,
                                    usage: sys::ProcUsage::default(),
                                }));
                            }
                        }
                    }
                }
            }
        }
        // Frontend-only hit: reuse `unit.ll` + `layer.cpk` + `delta.json` across `-O` / PGO switches!
        if local_ir.is_file() {
            let ir_sha256 = io(fs::read_to_string(&ir_sha_file))?.trim().to_string();
            let layer_sha256 = io(sha256::file_hash(&packed))?;
            let (shards, objects) = slice_ir_for_backend(module, &local_ir, &directory, bk)?;
            return Ok(Front::Ready(Built {
                key,
                delta: read_json_strict(&saved)?,
                row: layer(module, &packed)?.0,
                ir_sha256,
                layer_sha256,
                objects,
                shards,
                cache_entries: Vec::new(),
                reused: true,
                shared_hit: false,
                external_dir: None,
                seconds: 0.0,
                usage: sys::ProcUsage::default(),
            }));
        }
    }

    // 2. Check cross-lane shared module cache (full hit OR frontend-only hit).
    if let Some(ref shared_root) = config.shared_module_cache {
        if let Some(restored) =
            try_restore_shared_module(shared_root, cache_dir, module, &key, bk, &directory)
        {
            return Ok(Front::Ready(restored));
        }
    }

    // 3. Compile fresh frontend (prefer persistent `--serve-object` worker pool,
    //    falling back transparently to per-module `--emit-object`).
    remove(&stamp)?;
    if let Some(bk_str) = bk {
        remove(&directory.join(objects_list_filename(bk_str)))?;
    }
    let source = format!("{module}.cinch");
    let source_path = directory.join(&source);
    if let Some(parent) = source_path.parent() {
        io(fs::create_dir_all(parent))?;
    }
    io(fs::write(&source_path, &config.graph.sources[module]))?;
    let requests_path = if !roots.is_empty() {
        let requests = directory.join("roots.json");
        write_json_atomic(
            &requests,
            &json::obj([
                ("schema", n(1)),
                ("units", array(roots.iter().cloned())),
                ("dictionaries", array([])),
                ("methods", array([])),
            ]),
        )?;
        Some(requests)
    } else {
        None
    };

    let started = Instant::now();
    let served = if let Some(mut worker) = serve_pool.checkout()? {
        let layers_json = array(config.graph.closure[module].iter().map(|dep| {
            let dep_dir = built[dep].external_dir.clone()
                .unwrap_or_else(|| config.out.join("modules").join(module_dir_name(dep)));
            json::obj([
                ("cpk", s(path_str(&dep_dir.join("layer.cpk")))),
                ("delta", s(path_str(&dep_dir.join("delta.json")))),
                ("key", s(&built[dep].layer_sha256)),
            ])
        }));
        let req = json::obj([
            ("name", s(&source)),
            ("source", s(path_str(&source_path))),
            ("ir", s(path_str(&local_ir))),
            ("abi", s(path_str(&packed))),
            (
                "roots",
                s(requests_path.as_ref().map(|p| path_str(p)).unwrap_or_default()),
            ),
            ("layers", layers_json),
        ]);
        match worker.run_request(&pack_interfaces::canonical(&req)) {
            Ok(code) => {
                serve_pool.checkin(worker);
                Some(code)
            }
            Err(_) => {
                serve_pool.record_dead(worker);
                None
            }
        }
    } else {
        None
    };

    let (delta, usage, requested) = if let Some(code) = served {
        if code != 0 && code != ROOTS_REQUESTED {
            return Ok(Front::Refused(
                fs::read_to_string(directory.join("unit.ll.diagnostics"))
                    .ok()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("serve-object exited with status {code}")),
            ));
        }
        let (row, metadata) = layer(module, &packed)?;
        let dep_deltas: Vec<&Json> = config.graph.closure[module]
            .iter()
            .map(|dep| &built[dep].delta)
            .collect();
        let delta = delta_of_from_layers(
            module,
            &row.1,
            &metadata,
            &config.base.manifest,
            &dep_deltas,
        )?;
        (delta, sys::ProcUsage::default(), requested_diagnostics(&directory, code))
    } else {
        let previous = provider(config, &directory, &config.graph.closure[module], built)?;
        let mut argv = vec![path_str(&config.compiler), "--emit-object".into()];
        if let Some(ref triple) = config.target_triple {
            argv.extend(["--target".into(), triple.clone()]);
        }
        if let Some(ref requests) = requests_path {
            argv.extend(["--object-roots".into(), path_str(requests)]);
        }
        argv.extend([
            "--interfaces".into(),
            path_str(&directory.join("provider.cpk")),
            "--objects".into(),
            path_str(&directory.join("objects.json")),
            source,
            "unit.ll".into(),
            "-".into(),
            "layer.cpk".into(),
        ]);
        let mut sub_env = config.env.clone();
        if std::env::var_os("CINCH_THREADS").is_none()
            && !sub_env.contains_key("CINCH_THREADS")
        {
            sub_env.insert("CINCH_THREADS".into(), "1".into());
        }
        let (code, log, usage) = capture_measured(&argv, &directory, Some(&sub_env))?;
        if code != 0 && code != ROOTS_REQUESTED {
            return Ok(Front::Refused(
                fs::read_to_string(directory.join("unit.ll.diagnostics"))
                    .ok()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(log),
            ));
        }
        let (row, metadata) = layer(module, &packed)?;
        let delta = delta_of(module, &row.1, &metadata, &previous)?;
        if !config.keep {
            remove(&directory.join("provider.cpk"))?;
        }
        (delta, usage, requested_diagnostics(&directory, code))
    };
    let (row, _) = layer(module, &packed)?;
    if let Some(diagnostics) = requested {
        // Checked and published, but its code calls library variants the
        // library object lacks: dependents compile against its package
        // while the requests are gathered. Write `delta.json` so `--serve-object`
        // dependents can read this module's layer delta, while omitting IR,
        // `key` stamp, and shared-cache publication so the next build compiles
        // it again against the grown library.
        write_json_atomic(&saved, &delta)?;
        let layer_sha256 = io(sha256::file_hash(&packed))?;
        return Ok(Front::Partial(
            Built {
                key,
                delta,
                row,
                ir_sha256: String::new(),
                layer_sha256,
                objects: Vec::new(),
                shards: Vec::new(),
                cache_entries: Vec::new(),
                reused: false,
                shared_hit: false,
                external_dir: None,
                seconds: started.elapsed().as_secs_f64(),
                usage,
            },
            diagnostics,
        ));
    }
    let ir_sha256 = io(sha256::file_hash(&local_ir))?;
    let layer_sha256 = io(sha256::file_hash(&packed))?;
    let (shards, objects) = slice_ir_for_backend(module, &local_ir, &directory, bk)?;
    write_json_atomic(&saved, &delta)?;
    io(fs::write(&ir_sha_file, format!("{ir_sha256}\n")))?;
    // Always write the frontend stamp & publish frontend artifacts (independent of backend/PGO).
    io(fs::write(stamp, &key))?;
    let result = Built {
        key,
        delta,
        row,
        ir_sha256,
        layer_sha256,
        objects,
        shards,
        cache_entries: Vec::new(),
        reused: false,
        shared_hit: false,
        external_dir: None,
        seconds: started.elapsed().as_secs_f64(),
        usage,
    };
    if let Some(ref shared_root) = config.shared_module_cache {
        publish_shared_frontend(shared_root, module, &directory, &result);
    }
    Ok(Front::Ready(result))
}

const PRIORITY_FRONTEND: u8 = 1;
const PRIORITY_OBJECT: u8 = 0;

type Job = Box<dyn FnOnce() + Send>;

struct PrioritizedJob {
    tier: u8,
    weight: u64,
    seq: Reverse<u64>,
    job: Job,
}

impl PartialEq for PrioritizedJob {
    fn eq(&self, other: &Self) -> bool {
        (self.tier, self.weight, self.seq) == (other.tier, other.weight, other.seq)
    }
}

impl Eq for PrioritizedJob {}

impl PartialOrd for PrioritizedJob {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PrioritizedJob {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.tier, self.weight, self.seq).cmp(&(other.tier, other.weight, other.seq))
    }
}

struct PoolQueue {
    heap: BinaryHeap<PrioritizedJob>,
    closed: bool,
    next_seq: u64,
}

struct Pool {
    state: Arc<(Mutex<PoolQueue>, Condvar)>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Pool {
    fn new(jobs: usize) -> Self {
        let state = Arc::new((
            Mutex::new(PoolQueue {
                heap: BinaryHeap::new(),
                closed: false,
                next_seq: 0,
            }),
            Condvar::new(),
        ));
        let threads = (0..jobs.max(1))
            .map(|_| {
                let state = state.clone();
                thread::spawn(move || loop {
                    let job = {
                        let (lock, cv) = &*state;
                        let mut q = lock.lock().unwrap();
                        loop {
                            if let Some(item) = q.heap.pop() {
                                break Some(item.job);
                            }
                            if q.closed {
                                break None;
                            }
                            q = cv.wait(q).unwrap();
                        }
                    };
                    match job {
                        Some(run) => run(),
                        None => break,
                    }
                })
            })
            .collect();
        Self { state, threads }
    }

    fn submit_priority(&self, tier: u8, weight: u64, job: impl FnOnce() + Send + 'static) {
        let (lock, cv) = &*self.state;
        let mut q = lock.lock().unwrap();
        let seq = Reverse(q.next_seq);
        q.next_seq = q.next_seq.wrapping_add(1);
        q.heap.push(PrioritizedJob {
            tier,
            weight,
            seq,
            job: Box::new(job),
        });
        cv.notify_one();
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        {
            let (lock, cv) = &*self.state;
            let mut q = lock.lock().unwrap();
            q.closed = true;
            cv.notify_all();
        }
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

enum Event {
    Front(String, Result<Front, String>),
    Object(
        String,
        usize,
        Result<(bool, Option<String>, u64, sys::ProcUsage), String>,
    ),
}

#[derive(Clone, Debug)]
pub struct PassOptions {
    pub jobs: usize,
    pub opt: usize,
    pub keep: bool,
    pub publish_interfaces: bool,
    pub clang: String,
    pub clang_flags: Vec<String>,
    pub output_bin: Option<PathBuf>,
    pub extra_roots: Vec<PathBuf>,
    /// Development links only. Unchanged modules retain the checked build’s optimization.
    pub prebuilt_stage: Option<PathBuf>,
    pub compare_modules: Option<BTreeMap<String, (String, String)>>,
    pub compare_main_ir: Option<String>,
    pub target_triple: Option<String>,
    pub skip_link: bool,
    pub link_flags: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct PassSummary {
    pub executable: PathBuf,
    pub executable_sha256: String,
    pub main_ll_sha256: String,
    pub module_digests: BTreeMap<String, (String, String)>, // module -> (ir_sha256, layer_sha256)
    pub compiled: usize,
    pub reused: usize,
    pub shared_reused: usize,
    pub objects_compiled: usize,
    pub objects_reused: usize,
    pub pgo_hash_mismatch_warnings: u64,
    pub frontend_usage: sys::ProcUsage,
    pub clang_usage: sys::ProcUsage,
    pub link_usage: sys::ProcUsage,
    pub seconds: f64,
}

/// Read `<stage_dir>/modules.json` returning `(main_ll_sha256, module_digests)`.
pub fn read_modules_manifest(
    path: &Path,
) -> Result<(String, BTreeMap<String, (String, String)>), String> {
    let doc = read_json_strict(path)?;
    let main_sha = text(field(&doc, "main_ll_sha256")?)?.to_string();
    let mut digests = BTreeMap::new();
    for (name, val) in map(field(&doc, "modules")?)? {
        let ir = text(field(val, "ir_sha256")?)?.to_string();
        let layer = text(field(val, "layer_sha256")?)?.to_string();
        digests.insert(name.clone(), (ir, layer));
    }
    Ok((main_sha, digests))
}

/// Write `<stage_dir>/modules.json` recording deterministic per-module digests.
pub fn write_modules_manifest(
    path: &Path,
    main_ll_sha256: &str,
    module_digests: &BTreeMap<String, (String, String)>,
) -> Result<(), String> {
    let modules_map: BTreeMap<String, Json> = module_digests
        .iter()
        .map(|(name, (ir, layer))| {
            (
                name.clone(),
                json::obj([("ir_sha256", s(ir)), ("layer_sha256", s(layer))]),
            )
        })
        .collect();
    let doc = json::obj([
        ("schema", n(1)),
        ("main_ll_sha256", s(main_ll_sha256)),
        ("modules", Json::Object(modules_map)),
    ]);
    write_json_atomic(path, &doc)
}

fn count_pgo_mismatch_warnings(log: &str) -> u64 {
    log.lines()
        .filter(|line| {
            line.contains("function control flow change detected (hash mismatch)")
                || line.contains("-Wprofile-instr-out-of-date")
        })
        .count() as u64
}

/// Remove orphaned subdirectories under `<out>/modules/` whose module no longer
/// exists in `graph.sources` (keeping `"Main"` and all active modules).
pub fn sweep_orphaned_module_dirs(out: &Path, graph: &Graph) -> usize {
    let modules_dir = out.join("modules");
    let Ok(entries) = fs::read_dir(&modules_dir) else {
        return 0;
    };
    let active: BTreeSet<String> = graph
        .sources
        .keys()
        .map(|name| module_dir_name(name))
        .collect();
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name != "Main" && !active.contains(&name) {
            if fs::remove_dir_all(&p).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

struct Builder {
    config: Arc<Config>,
    serve_pool: Arc<ServeObjectPool>,
    pinned_roots: BTreeMap<String, Vec<Json>>,
    roots: BTreeMap<String, Vec<Json>>,
    pruned_modules: BTreeSet<String>,
    shared_roots_path: Option<PathBuf>,
    built: BTreeMap<String, Arc<Built>>,
    pending_entries: BTreeMap<String, Vec<Option<String>>>,
    pool: Pool,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    objects_pending: usize,
    compiled: usize,
    reused: usize,
    shared_reused: usize,
    objects_compiled: usize,
    objects_reused: usize,
    pgo_mismatch_warnings: u64,
    frontend_usage: sys::ProcUsage,
    clang_usage: sys::ProcUsage,
    link_usage: sys::ProcUsage,
    cache: Arc<ObjectCache>,
}

impl Builder {
    fn roots_from(&mut self, diagnostics: &str) -> Vec<(String, Json)> {
        let requests = bootstrap_objects::requested_roots(diagnostics);
        requests
            .get("units")
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(|unit| {
                let symbol = unit.get_str("symbol")?;
                let owner = self
                    .config
                    .graph
                    .sources
                    .keys()
                    .filter(|name| symbol.starts_with(&format!("{name}.")))
                    .max_by_key(|n| n.len())?;
                if owner == "Main" || self.roots.get(owner).is_some_and(|r| r.contains(unit)) {
                    None
                } else {
                    Some((owner.clone(), unit.clone()))
                }
            })
            .collect()
    }

    fn has_non_pinned_roots(&self, module: &str) -> bool {
        let cur = self.roots.get(module).map(Vec::as_slice).unwrap_or(&[]);
        let pin = self
            .pinned_roots
            .get(module)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        cur.iter().any(|r| !pin.contains(r))
    }

    fn prune_module_roots_to_pinned(&mut self, module: &str) -> Result<(), String> {
        let pin = self
            .pinned_roots
            .get(module)
            .cloned()
            .unwrap_or_default();
        if pin.is_empty() {
            self.roots.remove(module);
        } else {
            self.roots.insert(module.to_string(), pin.clone());
        }
        // Persist pruned module entry locally and in shared `module-roots.json`.
        let doc = self.roots_json();
        write_json_atomic(&self.config.out.join("discovered-roots.json"), &doc)?;
        if let Some(ref shared) = self.shared_roots_path {
            if shared.is_file() {
                if let Ok(mut existing) = read_json_strict(shared) {
                    if let Some(mods) = existing
                        .as_object_mut()
                        .and_then(|o| o.get_mut("modules"))
                        .and_then(Json::as_object_mut)
                    {
                        if pin.is_empty() {
                            mods.remove(module);
                        } else {
                            mods.insert(module.to_string(), array(pin));
                        }
                        let _ = write_json_atomic(shared, &existing);
                    }
                }
            }
        }
        Ok(())
    }

    fn object_done(
        &mut self,
        module: String,
        idx: usize,
        result: Result<(bool, Option<String>, u64, sys::ProcUsage), String>,
    ) -> Result<(), String> {
        self.objects_pending -= 1;
        let (reused, entry_name, pgo_warns, usage) = result?;
        self.pgo_mismatch_warnings += pgo_warns;
        merge_usage(&mut self.clang_usage, &usage);
        if reused {
            self.objects_reused += 1;
        } else {
            self.objects_compiled += 1;
        }
        if let (Some(slots), Some(name)) = (self.pending_entries.get_mut(&module), entry_name) {
            if idx < slots.len() {
                slots[idx] = Some(name);
            }
        }
        Ok(())
    }

    fn finish_objects(&mut self) -> Result<(), String> {
        while self.objects_pending > 0 {
            match self.rx.recv().map_err(|e| e.to_string())? {
                Event::Object(m, idx, r) => self.object_done(m, idx, r)?,
                Event::Front(..) => return Err("unexpected frontend completion".into()),
            }
        }
        let bk = self.config.backend_key.clone();
        let shared_root = self.config.shared_module_cache.clone();
        for (name, b) in &mut self.built {
            // Frozen objects were built with the ladder's flags. Never publish
            // them under the local backend key, even after a frontend miss.
            if b.shards.is_empty() {
                self.objects_reused += b.objects.len();
                continue;
            }
            let local_dir = self.config.out.join("modules").join(module_dir_name(name));
            if let Some(ref bk_str) = bk {
                write_json_atomic(
                    &local_dir.join(objects_list_filename(bk_str)),
                    &array(b.objects.iter().map(|p| s(path_str(p)))),
                )?;
            }
            if let Some(slots) = self.pending_entries.remove(name) {
                if let Some(entries) = slots.into_iter().collect::<Option<Vec<String>>>() {
                    Arc::make_mut(b).cache_entries = entries;
                    if let (Some(ref shared), Some(ref bk_str)) = (&shared_root, &bk) {
                        publish_shared_backend_objects(shared, name, &local_dir, b, bk_str);
                    }
                }
            }
        }
        Ok(())
    }

    fn schedule_objects(&mut self, module: &str, b: &Built) {
        static STORE: Mutex<()> = Mutex::new(());
        if b.shards.is_empty() {
            return;
        }
        let cacheable = self.config.backend_key.is_some();
        if cacheable {
            self.pending_entries
                .insert(module.to_string(), vec![None; b.shards.len()]);
        }
        for (idx, (shard, target)) in b.shards.iter().zip(&b.objects).enumerate() {
            let (shard, target) = (shard.clone(), target.clone());
            let cache = self.cache.clone();
            let config = self.config.clone();
            let tx = self.tx.clone();
            let mod_name = module.to_string();
            let shard_bytes = fs::metadata(&shard).map(|m| m.len()).unwrap_or(0);
            self.objects_pending += 1;
            self.pool.submit_priority(PRIORITY_OBJECT, shard_bytes, move || {
                let result = (|| {
                    let mut flags = vec![format!("-O{}", config.opt), "-Wno-override-module".into()];
                    if sys::host_system() == "Linux" {
                        flags.extend(["-ffunction-sections".into(), "-fdata-sections".into()]);
                    }
                    flags.extend(config.clang_flags.iter().cloned());
                    let entry = if cacheable && ObjectCache::admits(&flags) {
                        Some(cache.key(&shard, &flags)?)
                    } else {
                        None
                    };
                    if let Some(ref entry_path) = entry {
                        if entry_path.is_file() {
                            remove(&target)?;
                            if fs::hard_link(entry_path, &target).is_err() {
                                io(fs::copy(entry_path, &target))?;
                            }
                            shared_cache::touch_mtime(entry_path);
                            let entry_name = entry_path
                                .file_name()
                                .unwrap()
                                .to_string_lossy()
                                .into_owned();
                            return Ok((true, Some(entry_name), 0, sys::ProcUsage::default()));
                        }
                    }
                    let mut argv = vec![config.clang.clone()];
                    argv.extend(flags);
                    argv.extend(["-c".into(), path_str(&shard), "-o".into(), path_str(&target)]);
                    let (code, log, usage) = capture_measured(&argv, shard.parent().unwrap(), None)?;
                    let pgo_warns = count_pgo_mismatch_warnings(&log);
                    if code != 0 {
                        return Err(format!(
                            "clang refused {}:\n{}",
                            shard.display(),
                            tail(&log, 2000)
                        ));
                    }
                    let entry_name = if let Some(ref entry_path) = entry {
                        let _guard = STORE.lock().map_err(|e| e.to_string())?;
                        cache.store(entry_path, &target)?;
                        Some(
                            entry_path
                                .file_name()
                                .unwrap()
                                .to_string_lossy()
                                .into_owned(),
                        )
                    } else {
                        None
                    };
                    Ok((false, entry_name, pgo_warns, usage))
                })();
                let _ = tx.send(Event::Object(mod_name, idx, result));
            });
        }
    }

    fn walk(&mut self) -> Result<Vec<(String, Json)>, String> {
        let weights = critical_path_weights(&self.config.graph);
        let mut modules: Vec<_> = self
            .config
            .graph
            .order
            .iter()
            .filter(|n| n.as_str() != "Main")
            .cloned()
            .collect();
        modules.sort_by(|a, b| {
            let wa = weights.get(a).copied().unwrap_or(0);
            let wb = weights.get(b).copied().unwrap_or(0);
            wb.cmp(&wa).then_with(|| a.cmp(b))
        });
        let mut queued = BTreeSet::new();
        let mut completed = BTreeSet::new();
        let mut running = 0;
        let mut requested = Vec::new();
        let mut errors = Vec::new();
        let mut library_requests = String::new();
        let mut partial_modules = Vec::new();
        loop {
            if errors.is_empty() {
                for name in &modules {
                    if !queued.contains(name)
                        && self.config.graph.imports[name]
                            .iter()
                            .all(|n| n == "Main" || completed.contains(n))
                    {
                        queued.insert(name.clone());
                        running += 1;
                        let config = self.config.clone();
                        let cache_dir = self.cache.directory.clone();
                        let serve_pool = self.serve_pool.clone();
                        let weight = weights.get(name).copied().unwrap_or(0);
                        let name = name.clone();
                        let built = self.config.graph.closure[&name]
                            .iter()
                            .map(|dep| (dep.clone(), self.built[dep].clone()))
                            .collect();
                        let roots = self.roots.get(&name).cloned().unwrap_or_default();
                        let tx = self.tx.clone();
                        self.pool.submit_priority(PRIORITY_FRONTEND, weight, move || {
                            let result =
                                build_one(&config, &cache_dir, &serve_pool, &name, &roots, &built);
                            let _ = tx.send(Event::Front(name, result));
                        });
                    }
                }
            }
            if running == 0 {
                break;
            }
            match self.rx.recv().map_err(|e| e.to_string())? {
                Event::Object(m, idx, r) => {
                    if let Err(e) = self.object_done(m, idx, r) {
                        errors.push(e);
                    }
                }
                Event::Front(name, result) => {
                    running -= 1;
                    match result {
                        Err(e) => errors.push(e),
                        Ok(Front::Partial(b, text)) if self.roots_from(&text).is_empty() => {
                            // Only the library lacks what this module calls:
                            // its dependents compile against its package, so
                            // one build gathers every module's requests.
                            library_requests.push_str(&text);
                            library_requests.push('\n');
                            partial_modules.push(name.clone());
                            self.compiled += 1;
                            self.built.insert(name.clone(), Arc::new(b));
                            completed.insert(name);
                        }
                        Ok(Front::Partial(_, text)) | Ok(Front::Refused(text)) => {
                            let wanted = self.roots_from(&text);
                            if !wanted.is_empty() {
                                for r in wanted {
                                    if !requested.contains(&r) {
                                        requested.push(r);
                                    }
                                }
                            } else if !self.pruned_modules.contains(&name)
                                && self.has_non_pinned_roots(&name)
                            {
                                // Stale root from shared/discovered roots may have been renamed
                                // or deleted; prune back to pinned roots and retry once.
                                println!(
                                    "roots: pruning stale non-pinned roots for {name} and retrying"
                                );
                                self.pruned_modules.insert(name.clone());
                                if let Err(e) = self.prune_module_roots_to_pinned(&name) {
                                    errors.push(e);
                                } else {
                                    queued.remove(&name);
                                }
                            } else {
                                errors.push(format!(
                                    "{name}:\n{}",
                                    text.chars().take(3000).collect::<String>()
                                ));
                            }
                        }
                        Ok(Front::Ready(mut b)) => {
                            // A contract change can force rechecking dependents
                            // without changing their generated machine-code inputs.
                            if let Some(stage) = &self.config.prebuilt {
                                if let Some(objects) = stage.objects_for_ir(&name, &b.ir_sha256) {
                                    b.objects.clone_from(objects);
                                    b.shards.clear();
                                }
                            }
                            merge_usage(&mut self.frontend_usage, &b.usage);
                            if let Some(ref expected) = self.config.compare_modules {
                                if let Some((exp_ir, exp_layer)) = expected.get(&name) {
                                    if exp_ir != &b.ir_sha256 {
                                        errors.push(format!(
                                            "stage-2 and stage-3 LLVM IR differ in module {name} (detected before clang link)"
                                        ));
                                        continue;
                                    }
                                    if exp_layer != &b.layer_sha256 {
                                        errors.push(format!(
                                            "canonical stage-2/stage-3 interface packages differ in module {name} (detected before clang link)"
                                        ));
                                        continue;
                                    }
                                }
                            }
                            if b.reused {
                                self.reused += 1;
                                if b.shared_hit {
                                    self.shared_reused += 1;
                                }
                            } else {
                                self.compiled += 1;
                                println!("{name}: checked and emitted in {:.1} s", b.seconds);
                            }
                            if !(self.config.skip_link && self.config.compare_modules.is_some()) {
                                self.schedule_objects(&name, &b);
                            }
                            self.built.insert(name.clone(), Arc::new(b));
                            completed.insert(name);
                        }
                    }
                }
            }
        }
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        if !partial_modules.is_empty() {
            let wanted = bootstrap_objects::requested_roots(&library_requests);
            let path = self.config.out.join("requested-library-roots.json");
            write_json_atomic(&path, &wanted)?;
            let count = |key: &str| wanted.get(key).and_then(Json::as_array).map_or(0, Vec::len);
            return Err(format!(
                "{} module(s) need roots the library object lacks ({} units, {} dictionaries, {} methods), gathered in one pass: {}\nadd them with `tooling/bootstrap.sh add-roots {}` and rebuild the library; modules: {}",
                partial_modules.len(),
                count("units"),
                count("dictionaries"),
                count("methods"),
                path.display(),
                path.display(),
                partial_modules.join(", ")
            ));
        }
        Ok(requested)
    }

    fn roots_json(&self) -> Json {
        json::obj([
            ("schema", n(1)),
            (
                "modules",
                Json::Object(
                    self.roots
                        .iter()
                        .filter(|(k, _)| self.config.graph.sources.contains_key(*k))
                        .map(|(k, v)| (k.clone(), array(v.iter().cloned())))
                        .collect(),
                ),
            ),
        ])
    }

    fn save_roots(&self) -> Result<(), String> {
        let doc = self.roots_json();
        write_json_atomic(&self.config.out.join("discovered-roots.json"), &doc)?;
        if let Some(ref shared) = self.shared_roots_path {
            let merged = if shared.is_file() {
                if let Ok(existing) = read_json_strict(shared) {
                    roots_merge::union_roots_json(&existing, &doc)
                        .map(|(m, _)| m)
                        .unwrap_or_else(|_| doc.clone())
                } else {
                    doc.clone()
                }
            } else {
                doc.clone()
            };
            let _ = write_json_atomic(shared, &merged);
        }
        Ok(())
    }

    fn add_roots(&mut self, requested: Vec<(String, Json)>) -> Result<(), String> {
        for (module, unit) in requested {
            let units = self.roots.entry(module).or_default();
            if !units.contains(&unit) {
                units.push(unit);
            }
        }
        for units in self.roots.values_mut() {
            units.sort_by(|a, b| {
                a.get_str("symbol")
                    .cmp(&b.get_str("symbol"))
                    .then(a.get_str("classes").cmp(&b.get_str("classes")))
            });
        }
        self.save_roots()
    }

    fn run(&mut self) -> Result<(), String> {
        for _ in 0..64 {
            self.finish_objects()?;
            let requested = self.walk()?;
            if requested.is_empty() {
                return Ok(());
            }
            println!("roots: {} requested; rebuilding", requested.len());
            self.add_roots(requested)?;
        }
        Err("root requests did not settle".into())
    }

    fn link(&mut self, output: &Path) -> Result<(String, Option<Row>), String> {
        for _ in 0..64 {
            self.finish_objects()?;
            let c = &self.config;
            let cacheable = c.backend_key.is_some();
            let modules: Vec<_> = c
                .graph
                .order
                .iter()
                .filter(|n| n.as_str() != "Main")
                .cloned()
                .collect();
            let main_source = c
                .graph
                .sources
                .get("Main")
                .ok_or("compiler graph has no Main")?;
            let main_front_key = hash(&array([
                n(MODULE_CACHE_SCHEMA),
                s(&c.compiler_id),
                s(&c.base.identity),
                Json::Bool(c.publish_interfaces),
                s(sha256::digest(main_source)),
                array(
                    modules
                        .iter()
                        .map(|name| {
                            let b = &self.built[name];
                            array([
                                s(name),
                                b.delta.get("iface_hash").cloned().unwrap_or(Json::Null),
                                s(hash(&b.delta)),
                            ])
                        })
                        .collect::<Vec<_>>(),
                ),
            ]));
            let skip_objects = c.skip_link && c.compare_main_ir.is_some();
            let entry = c.prebuilt.as_ref().and_then(|stage| {
                let dir = stage.stage.join("modules/Main");
                (fs::read_to_string(dir.join("front.key")).ok().as_deref() == Some(&main_front_key)
                    && dir.join("main.o").is_file()
                    && dir.join("main.ll.cpk").is_file()
                    && sha256::file_hash(&dir.join("main.ll")).ok().as_ref() == Some(&stage.main_ir))
                    .then_some(dir)
            });
            let link_key = hash(&array([
                s(io(sha256::file_hash(&c.base.runtime))?),
                array(c.link_flags.iter().map(s)),
                s(c.prebuilt.as_ref().map(|stage| path_str(&stage.stage)).unwrap_or_default()),
                s(&main_front_key),
                n(c.opt),
                s(&c.clang_toolchain),
                s(c.flags_key.as_deref().unwrap_or("__uncached__")),
                if skip_objects {
                    array([])
                } else {
                    array(
                        modules
                            .iter()
                            .map(|name| {
                                let b = &self.built[name];
                                Ok(array([
                                    s(name),
                                    array(
                                        b.objects
                                            .iter()
                                            .map(|p| io(sha256::file_hash(p)).map(s))
                                            .collect::<Result<Vec<_>, String>>()?,
                                    ),
                                ]))
                            })
                            .collect::<Result<Vec<_>, String>>()?,
                    )
                },
            ]));
            let directory = c.out.join("modules/Main");
            io(fs::create_dir_all(&directory))?;
            let front_stamp = directory.join("front.key");
            let link_stamp = directory.join("key");
            let inputs = entry.as_ref().unwrap_or(&directory);
            let main_ll = inputs.join("main.ll");
            let main_o = inputs.join("main.o");
            let main_cpk = inputs.join("main.ll.cpk");
            let link_objects_path = c.out.join("link-objects.json");
            if cacheable
                && fs::read_to_string(&link_stamp).ok().as_deref() == Some(&link_key)
                && (c.skip_link || output.is_file())
                && main_ll.is_file()
                && (skip_objects || ((main_o.is_file() || c.prebuilt.is_some()) && link_objects_path.is_file()))
                && (!c.publish_interfaces || main_cpk.is_file())
            {
                println!("entry: reused");
                let main_row = if c.publish_interfaces {
                    let bytes = io(fs::read(&main_cpk))?;
                    let docs = PackedInterfaces::parse(&bytes)?.documents()?;
                    let row = docs
                        .into_iter()
                        .find(|(m, _, _)| m == "Main")
                        .ok_or("main.ll.cpk missing Main interface row")?;
                    Some(row)
                } else {
                    None
                };
                return Ok((io(sha256::file_hash(&main_ll))?, main_row));
            }
            remove(&link_stamp)?;
            let started = Instant::now();
            let need_frontend = fs::read_to_string(&front_stamp).ok().as_deref()
                != Some(&main_front_key)
                || !main_ll.is_file()
                || (c.publish_interfaces && !main_cpk.is_file());
            if entry.is_none() && need_frontend {
                remove(&front_stamp)?;
                io(fs::write(directory.join("Main.cinch"), main_source))?;
                provider(c, &directory, &modules, &self.built)?;
                let mode = if c.publish_interfaces {
                    "--emit-ir-with-interfaces"
                } else {
                    "--emit-ir-only"
                };
                let mut argv = vec![
                    path_str(&c.compiler),
                    mode.into(),
                ];
                if let Some(ref triple) = c.target_triple {
                    argv.extend(["--target".into(), triple.clone()]);
                }
                argv.extend([
                    "--interfaces".into(),
                    path_str(&directory.join("provider.cpk")),
                    "--objects".into(),
                    path_str(&directory.join("objects.json")),
                    "Main.cinch".into(),
                    "main.ll".into(),
                ]);
                let (code, log, f_usage) = capture_measured(&argv, &directory, Some(&c.env))?;
                merge_usage(&mut self.frontend_usage, &f_usage);
                if code != 0 {
                    let diagnostics =
                        fs::read_to_string(directory.join("main.ll.diagnostics")).unwrap_or(log);
                    let wanted = self.roots_from(&diagnostics);
                    if wanted.is_empty() {
                        return Err(format!(
                            "the entry did not compile:\n{}",
                            tail(&diagnostics, 3000)
                        ));
                    }
                    println!("roots: the entry requested {}; rebuilding", wanted.len());
                    self.add_roots(wanted)?;
                    self.run()?;
                    continue;
                }
                io(fs::write(&front_stamp, &main_front_key))?;
            }
            let main_ll_sha = io(sha256::file_hash(&main_ll))?;
            if let Some(ref exp_main) = c.compare_main_ir {
                if exp_main != &main_ll_sha {
                    return Err(
                        "stage-2 and stage-3 LLVM IR differ in entry Main (detected before clang link)"
                            .into(),
                    );
                }
            }
            let main_row = if c.publish_interfaces {
                let bytes = io(fs::read(&main_cpk))?;
                let docs = PackedInterfaces::parse(&bytes)?.documents()?;
                let row = docs
                    .into_iter()
                    .find(|(m, _, _)| m == "Main")
                    .ok_or("main.ll.cpk missing Main interface row")?;
                Some(row)
            } else {
                None
            };
            if !(c.skip_link && c.compare_main_ir.is_some()) {
                let matching_main = c.prebuilt.as_ref()
                    .filter(|stage| stage.main_ir == main_ll_sha)
                    .map(|stage| stage.stage.join("modules/Main/main.o"))
                    .filter(|path| path.is_file());
                if entry.is_none() && matching_main.is_none() {
                    let mut flags = vec![format!("-O{}", c.opt), "-Wno-override-module".into()];
                    if sys::host_system() == "Linux" {
                        flags.extend(["-ffunction-sections".into(), "-fdata-sections".into()]);
                    }
                    flags.extend(c.clang_flags.iter().cloned());
                    let cached = if cacheable { Some(self.cache.key(&main_ll, &flags)?) } else { None };
                    // A previous hit can be hardlinked to the cache. Never compile over it.
                    remove(&main_o)?;
                    if let Some(hit) = cached.as_ref().filter(|p| p.is_file()) {
                        io(fs::copy(hit, &main_o))?;
                        shared_cache::touch_mtime(hit);
                    } else {
                        let mut argv = vec![c.clang.clone()];
                        argv.extend(flags);
                        argv.extend(["-c".into(), "main.ll".into(), "-o".into(), "main.o".into()]);
                        let (code, log, usage) = capture_measured(&argv, &directory, None)?;
                        merge_usage(&mut self.clang_usage, &usage);
                        self.pgo_mismatch_warnings += count_pgo_mismatch_warnings(&log);
                        if code != 0 {
                            return Err(format!("clang refused main.ll:\n{}", tail(&log, 3000)));
                        }
                        if let Some(path) = cached {
                            self.cache.store(&path, &main_o)?;
                        }
                    }
                }

                let mut link_objs: Vec<PathBuf> = vec![matching_main.unwrap_or(main_o)];
                for name in &modules {
                    link_objs.extend(self.built[name].objects.iter().cloned());
                }
                let rel_objs: Vec<Json> = link_objs
                    .iter()
                    .map(|p| {
                        let rel = p.strip_prefix(&c.out).unwrap_or(p);
                        s(path_str(rel))
                    })
                    .collect();
                write_json_atomic(
                    &link_objects_path,
                    &json::obj([
                        ("schema", n(1)),
                        ("target", s(&c.base.target)),
                        ("base_object", s(path_str(&c.base.object))),
                        ("objects", Json::Array(rel_objs)),
                    ]),
                )?;
                if !c.skip_link {
                    let mut argv = vec![
                        c.clang.clone(),
                        format!("-O{}", c.opt),
                        "-Wno-override-module".into(),
                    ];
                    let tgt = c.target_triple.as_deref().unwrap_or(&c.base.target);
                    if tgt.contains("-apple-") || tgt.contains("-darwin") {
                        argv.push("-Wl,-dead_strip".into());
                    } else if tgt.contains("-linux-") {
                        argv.push("-Wl,--gc-sections".into());
                    }
                    argv.extend(c.clang_flags.iter().cloned());
                    for obj in &link_objs {
                        argv.push(path_str(obj));
                    }
                    argv.extend([
                        path_str(&c.base.object),
                        path_str(&c.base.runtime),
                        "-o".into(),
                        path_str(output),
                    ]);
                    if tgt.contains("-linux-") {
                        argv.extend(["-ldl".into(), "-lpthread".into(), "-lm".into()]);
                    } else if tgt.contains("-freebsd")
                        || tgt.contains("-openbsd")
                        || tgt.contains("-netbsd")
                        || tgt.contains("-dragonfly")
                    {
                        argv.extend(["-lpthread".into(), "-lm".into()]);
                    } else if tgt.contains("-illumos") || tgt.contains("-solaris") {
                        argv.extend(["-lsocket".into(), "-lnsl".into(), "-lpthread".into(), "-lm".into()]);
                    }
                    argv.extend(c.link_flags.iter().cloned());
                    let (code, log, l_usage) = capture_measured(&argv, &directory, None)?;
                    merge_usage(&mut self.link_usage, &l_usage);
                    self.pgo_mismatch_warnings += count_pgo_mismatch_warnings(&log);
                    if code != 0 {
                        return Err(format!("the link failed:\n{}", tail(&log, 3000)));
                    }
                }
            }
            if cacheable {
                io(fs::write(&link_stamp, &link_key))?;
            }
            println!(
                "entry: {}{} in {:.1} s",
                if entry.is_some() { "reused from ladder" } else { "built" },
                if c.skip_link { " (link skipped)" } else { " and linked" },
                started.elapsed().as_secs_f64()
            );
            return Ok((main_ll_sha, main_row));
        }
        Err("entry root requests did not settle".into())
    }
}

fn tail(text: &str, count: usize) -> &str {
    let at = text
        .char_indices()
        .rev()
        .nth(count.saturating_sub(1))
        .map(|(i, _)| i)
        .unwrap_or(0);
    &text[at..]
}

pub fn load_roots_files(files: &[PathBuf]) -> Result<BTreeMap<String, Vec<Json>>, String> {
    let mut roots: BTreeMap<String, Vec<Json>> = BTreeMap::new();
    for file in files {
        if file.is_file() {
            let doc = read_json_strict(file)?;
            for (name, units) in map(field(&doc, "modules")?)? {
                for unit in list(units)? {
                    let entry = roots.entry(name.clone()).or_default();
                    if !entry.contains(unit) {
                        entry.push(unit.clone());
                    }
                }
            }
        }
    }
    Ok(roots)
}

#[allow(clippy::too_many_arguments)]
pub fn run_pass(
    ctx: &BootstrapContext,
    compiler: &Path,
    pass_out: &Path,
    environment: &BTreeMap<String, String>,
    base: &Base,
    graph: &Graph,
    cache: Arc<ObjectCache>,
    shared_cache: Option<&Path>,
    opts: &PassOptions,
) -> Result<PassSummary, String> {
    let started = Instant::now();
    io(fs::create_dir_all(pass_out))?;
    sweep_orphaned_module_dirs(pass_out, graph);

    let compiler_id = io(sha256::file_hash(compiler))?;
    let flags_key = flags_cache_key(&opts.clang_flags)?;
    let backend_key = compute_backend_key(opts.opt, &cache.toolchain, flags_key.as_deref());
    let shared_module_cache = shared_cache.map(|c| c.join("module-cache"));
    let shared_roots_path = shared_cache.map(|c| c.join("module-roots.json"));

    let pinned_path = ctx.root.join("compiler/pins/module-object-roots.json");
    let pinned_roots = load_roots_files(std::slice::from_ref(&pinned_path))?;
    let mut root_files = vec![pinned_path];
    if let Some(ref shared_roots) = shared_roots_path {
        root_files.push(shared_roots.clone());
    }
    root_files.extend(opts.extra_roots.iter().cloned());
    root_files.push(pass_out.join("discovered-roots.json"));
    let mut roots = load_roots_files(&root_files)?;
    // Drop roots for modules no longer in the graph.
    roots.retain(|name, _| graph.sources.contains_key(name));

    let config = Arc::new(Config {
        out: pass_out.to_path_buf(),
        compiler: compiler.to_path_buf(),
        compiler_id,
        clang: opts.clang.clone(),
        clang_toolchain: cache.toolchain.clone(),
        clang_flags: opts.clang_flags.clone(),
        flags_key,
        backend_key,
        opt: opts.opt,
        keep: opts.keep,
        publish_interfaces: opts.publish_interfaces,
        env: environment.clone(),
        base: base.clone(),
        graph: graph.clone(),
        shared_module_cache,
        prebuilt: opts.prebuilt_stage.as_deref().map(StageModules::load).transpose()?,
        compare_modules: opts.compare_modules.clone(),
        compare_main_ir: opts.compare_main_ir.clone(),
        target_triple: opts.target_triple.clone(),
        skip_link: opts.skip_link,
        link_flags: opts.link_flags.clone(),
    });
    let (tx, rx) = mpsc::channel();
    let serve_pool = ServeObjectPool::new(config.clone())?;
    let mut builder = Builder {
        config,
        serve_pool,
        pinned_roots,
        roots,
        pruned_modules: BTreeSet::new(),
        shared_roots_path,
        built: BTreeMap::new(),
        pending_entries: BTreeMap::new(),
        pool: Pool::new(opts.jobs),
        tx,
        rx,
        objects_pending: 0,
        compiled: 0,
        reused: 0,
        shared_reused: 0,
        objects_compiled: 0,
        objects_reused: 0,
        pgo_mismatch_warnings: 0,
        frontend_usage: sys::ProcUsage::default(),
        clang_usage: sys::ProcUsage::default(),
        link_usage: sys::ProcUsage::default(),
        cache,
    };
    let run_res = builder.run();
    let serve_usage = builder.serve_pool.shutdown();
    merge_usage(&mut builder.frontend_usage, &serve_usage);
    run_res?;
    let executable = opts
        .output_bin
        .clone()
        .unwrap_or_else(|| pass_out.join("cinch"));
    let (main_ll_sha256, main_row) = builder.link(&executable)?;
    if opts.publish_interfaces {
        let mut all_rows: Vec<Row> = builder
            .built
            .values()
            .map(|b| b.row.clone())
            .collect();
        if let Some(row) = main_row {
            all_rows.push(row);
        }
        all_rows.sort_by(|a, b| a.0.cmp(&b.0));
        let packed = pack_interfaces::pack(&all_rows, None)?;
        pack_interfaces::publish(&pass_out.join("compiler.ll.cpk"), &packed)?;
    }
    let executable_sha256 = if opts.skip_link {
        String::new()
    } else {
        io(sha256::file_hash(&executable))?
    };
    let module_digests: BTreeMap<String, (String, String)> = builder
        .built
        .iter()
        .map(|(name, b)| (name.clone(), (b.ir_sha256.clone(), b.layer_sha256.clone())))
        .collect();
    write_modules_manifest(
        &pass_out.join("modules.json"),
        &main_ll_sha256,
        &module_digests,
    )?;
    Ok(PassSummary {
        executable,
        executable_sha256,
        main_ll_sha256,
        module_digests,
        compiled: builder.compiled,
        reused: builder.reused,
        shared_reused: builder.shared_reused,
        objects_compiled: builder.objects_compiled,
        objects_reused: builder.objects_reused,
        pgo_hash_mismatch_warnings: builder.pgo_mismatch_warnings,
        frontend_usage: builder.frontend_usage,
        clang_usage: builder.clang_usage,
        link_usage: builder.link_usage,
        seconds: started.elapsed().as_secs_f64(),
    })
}

pub fn diff_passes(a: &PassSummary, b: &PassSummary) -> Vec<String> {
    let mut diffs = Vec::new();
    for (name, (ir_a, layer_a)) in &a.module_digests {
        match b.module_digests.get(name) {
            None => diffs.push(format!("{name} (missing in second pass)")),
            Some((ir_b, layer_b)) => {
                if ir_a != ir_b {
                    diffs.push(format!("{name} (unit.ll differs)"));
                } else if layer_a != layer_b {
                    diffs.push(format!("{name} (layer.cpk differs)"));
                }
            }
        }
    }
    if a.main_ll_sha256 != b.main_ll_sha256 {
        diffs.push("Main (main.ll differs)".into());
    }
    if !a.executable_sha256.is_empty()
        && !b.executable_sha256.is_empty()
        && a.executable_sha256 != b.executable_sha256
        && diffs.is_empty()
    {
        diffs.push("cinch (linked executable differs)".into());
    }
    diffs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_schema10_row(module: &str) -> Row {
        let iface = json::obj([
            ("schema", Json::Int(10)),
            ("module", s(module)),
            ("runtime_abi", Json::Int(10)),
            ("source_hash", s("src-hash")),
            ("imports", array([])),
            (
                "exports",
                json::obj([
                    ("values", array([])),
                    ("types", array([])),
                    ("signatures", array([])),
                    ("instances", array([])),
                    ("fixities", array([])),
                    ("reexports", array([])),
                ]),
            ),
            (
                "abi",
                json::obj([
                    ("convention", s("uniform-word, curried apply stub")),
                    ("symbols", array([])),
                    ("layouts", array([])),
                ]),
            ),
        ]);
        (module.to_string(), format!("iface-{module}"), iface)
    }

    #[test]
    fn flags_cache_key_handles_empty_pgo_use_and_rejects_generate() {
        assert_eq!(flags_cache_key(&[]).unwrap(), Some(String::new()));
        let tmp = sys::TempDir::new("cinch-modbuild-flags-").unwrap();
        let prof = tmp.path().join("p.profdata");
        fs::write(&prof, b"profdata-bytes").unwrap();
        let k1 = flags_cache_key(&[
            format!("-fprofile-use={}", prof.display()),
            "-Wno-profile-instr-out-of-date".into(),
        ])
        .unwrap()
        .unwrap();
        let prof2 = tmp.path().join("other.profdata");
        fs::write(&prof2, b"profdata-bytes").unwrap();
        let k2 = flags_cache_key(&[
            format!("-fprofile-use={}", prof2.display()),
            "-Wno-profile-instr-out-of-date".into(),
        ])
        .unwrap()
        .unwrap();
        assert_eq!(k1, k2, "same profdata bytes must produce the same backend key");
        assert_eq!(
            flags_cache_key(&["-fprofile-generate=/tmp/raw".into()]).unwrap(),
            None
        );
    }

    #[test]
    fn frontend_key_is_independent_of_opt_clang_and_pgo_flags() {
        let graph = module_graph(BTreeMap::from([
            ("A.cinch".into(), b"\n".to_vec()),
            ("B.cinch".into(), b"import A\n".to_vec()),
        ]))
        .unwrap();
        let base = Base {
            runtime: PathBuf::new(),
            object: PathBuf::new(),
            object_sha: String::new(),
            interface_package: PathBuf::new(),
            interface_package_sha: String::new(),
            target: "target".into(),
            manifest: json::obj([]),
            rows: BTreeMap::new(),
            identity: "base".into(),
            stub: PathBuf::new(),
            stub_sha: String::new(),
            stub_fnv: String::new(),
        };
        let cfg_o1 = Config {
            out: PathBuf::new(),
            compiler: PathBuf::new(),
            compiler_id: "compiler".into(),
            clang: "clang".into(),
            clang_toolchain: "clang-19".into(),
            clang_flags: Vec::new(),
            flags_key: Some(String::new()),
            backend_key: compute_backend_key(1, "clang-19", Some("")),
            opt: 1,
            keep: false,
            publish_interfaces: false,
            env: BTreeMap::new(),
            base: base.clone(),
            graph: graph.clone(),
            shared_module_cache: None,
            prebuilt: None,
            compare_modules: None,
            compare_main_ir: None,
            target_triple: None,
            skip_link: false,
            link_flags: Vec::new(),
        };
        let mut cfg_o2_pgo = cfg_o1.clone();
        cfg_o2_pgo.opt = 2;
        cfg_o2_pgo.clang_toolchain = "clang-20".into();
        cfg_o2_pgo.flags_key = Some("pgo-hash-xyz".into());
        cfg_o2_pgo.backend_key = compute_backend_key(2, "clang-20", Some("pgo-hash-xyz"));

        let delta = json::obj([("iface_hash", s("contract")), ("units", array([]))]);
        let built = BTreeMap::from([(
            "A".into(),
            Arc::new(Built {
                key: "kA".into(),
                delta,
                row: ("A".into(), "contract".into(), json::obj([])),
                ir_sha256: "irA".into(),
                layer_sha256: "layerA".into(),
                objects: Vec::new(),
                shards: Vec::new(),
                cache_entries: Vec::new(),
                reused: false,
                shared_hit: false,
                external_dir: None,
                seconds: 0.0,
                usage: sys::ProcUsage::default(),
            }),
        )]);
        assert_eq!(
            frontend_key(&cfg_o1, "B", &[], &built),
            frontend_key(&cfg_o2_pgo, "B", &[], &built),
            "changing -O, clang version, or PGO flags must NOT invalidate frontend key"
        );
        assert_ne!(cfg_o1.backend_key, cfg_o2_pgo.backend_key);
    }

    #[test]
    fn shared_module_cache_supports_full_hit_and_frontend_only_hit_across_backends() {
        let tmp = sys::TempDir::new("cinch-modbuild-shared-").unwrap();
        let shared_root = tmp.path().join("shared/module-cache");
        let obj_cache = tmp.path().join("shared/shard-cache");
        let lane_a = tmp.path().join("lane-a/modules/Demo");
        let lane_b = tmp.path().join("lane-b/modules/Demo");
        let lane_c = tmp.path().join("lane-c/modules/Demo");
        fs::create_dir_all(&obj_cache).unwrap();
        fs::create_dir_all(&lane_a).unwrap();
        fs::create_dir_all(&lane_b).unwrap();
        fs::create_dir_all(&lane_c).unwrap();

        let row = sample_schema10_row("Demo");
        let packed =
            pack_interfaces::pack(&[row.clone()], Some(&json::obj([("units", array([]))]))).unwrap();
        fs::write(lane_a.join("layer.cpk"), &packed).unwrap();
        fs::write(lane_a.join("unit.ll"), b"define i64 @Demo.f() { ret i64 1 }\n").unwrap();
        let delta = json::obj([
            ("module", s("Demo")),
            ("iface_hash", s("iface-Demo")),
            ("units", array([])),
            ("constructors", json::obj([])),
            ("dictionaries", json::obj([])),
            ("method_families", array([])),
        ]);
        write_json_atomic(&lane_a.join("delta.json"), &delta).unwrap();
        fs::write(obj_cache.join("entry0.o"), b"fake-o1-object").unwrap();

        let built = Built {
            key: "fe-key-demo".into(),
            delta: delta.clone(),
            row,
            ir_sha256: "ir-sha-demo".into(),
            layer_sha256: sha256::digest(&packed),
            objects: vec![lane_a.join("objects.bk1/unit.shard0.o")],
            shards: Vec::new(),
            cache_entries: vec!["entry0.o".into()],
            reused: false,
            shared_hit: false,
            external_dir: None,
            seconds: 0.1,
            usage: sys::ProcUsage::default(),
        };
        publish_shared_backend_objects(&shared_root, "Demo", &lane_a, &built, "bk1");

        // Same backend (`bk1`) -> full hit (0 frontend, 0 clang).
        let full_hit = try_restore_shared_module(
            &shared_root,
            &obj_cache,
            "Demo",
            "fe-key-demo",
            Some("bk1"),
            &lane_b,
        )
        .expect("lane B should get full hit for bk1");
        assert!(full_hit.reused && full_hit.shared_hit);
        assert!(full_hit.shards.is_empty(), "full hit must schedule 0 clang jobs");
        assert_eq!(fs::read(&full_hit.objects[0]).unwrap(), b"fake-o1-object");

        // Different backend (`bk2`, e.g. -O2 or PGO) -> frontend-only hit (0 frontend, schedules clang on unit.ll).
        let fe_hit = try_restore_shared_module(
            &shared_root,
            &obj_cache,
            "Demo",
            "fe-key-demo",
            Some("bk2"),
            &lane_c,
        )
        .expect("lane C should get frontend-only hit for bk2");
        assert!(fe_hit.reused && fe_hit.shared_hit);
        assert_eq!(fe_hit.shards.len(), 1, "frontend hit should schedule clang on unit.ll");
        assert!(lane_c.join("unit.ll").is_file());
    }

    #[test]
    fn sweep_orphaned_module_dirs_removes_deleted_modules_only() {
        let tmp = sys::TempDir::new("cinch-modbuild-orphan-").unwrap();
        let mods = tmp.path().join("modules");
        fs::create_dir_all(mods.join("Keep")).unwrap();
        fs::create_dir_all(mods.join("Main")).unwrap();
        fs::create_dir_all(mods.join("DeletedMod")).unwrap();
        let graph = module_graph(BTreeMap::from([
            ("Keep.cinch".into(), b"\n".to_vec()),
            ("Main.cinch".into(), b"import Keep\n".to_vec()),
        ]))
        .unwrap();
        let removed = sweep_orphaned_module_dirs(tmp.path(), &graph);
        assert_eq!(removed, 1);
        assert!(mods.join("Keep").is_dir());
        assert!(mods.join("Main").is_dir());
        assert!(!mods.join("DeletedMod").exists());
    }

    #[test]
    fn dependency_source_bodies_do_not_invalidate_contract_keys() {
        let graph = module_graph(BTreeMap::from([
            ("A.cinch".into(), b"\n".to_vec()),
            ("B.cinch".into(), b"import A\n".to_vec()),
        ]))
        .unwrap();
        let base = Base {
            runtime: PathBuf::new(),
            object: PathBuf::new(),
            object_sha: String::new(),
            interface_package: PathBuf::new(),
            interface_package_sha: String::new(),
            target: "target".into(),
            manifest: json::obj([]),
            rows: BTreeMap::new(),
            identity: "base".into(),
            stub: PathBuf::new(),
            stub_sha: String::new(),
            stub_fnv: String::new(),
        };
        let config = Config {
            out: PathBuf::new(),
            compiler: PathBuf::new(),
            compiler_id: "compiler".into(),
            clang: "clang".into(),
            clang_toolchain: "clang-20".into(),
            clang_flags: Vec::new(),
            flags_key: Some(String::new()),
            backend_key: Some("bk".into()),
            opt: 1,
            keep: false,
            publish_interfaces: false,
            env: BTreeMap::new(),
            base,
            graph,
            shared_module_cache: None,
            prebuilt: None,
            compare_modules: None,
            compare_main_ir: None,
            target_triple: None,
            skip_link: false,
            link_flags: Vec::new(),
        };
        let delta = json::obj([("iface_hash", s("contract")), ("units", array([]))]);
        let mut built = BTreeMap::from([(
            "A".into(),
            Arc::new(Built {
                key: "kA".into(),
                delta,
                row: (
                    "A".into(),
                    "contract".into(),
                    json::obj([("source_hash", s("before"))]),
                ),
                ir_sha256: "irA".into(),
                layer_sha256: "layerA".into(),
                objects: Vec::new(),
                shards: Vec::new(),
                cache_entries: Vec::new(),
                reused: false,
                shared_hit: false,
                external_dir: None,
                seconds: 0.0,
                usage: sys::ProcUsage::default(),
            }),
        )]);
        let before = frontend_key(&config, "B", &[], &built);
        Arc::make_mut(built.get_mut("A").unwrap()).row.2 =
            json::obj([("source_hash", s("after"))]);
        assert_eq!(before, frontend_key(&config, "B", &[], &built));
        set(
            &mut Arc::make_mut(built.get_mut("A").unwrap()).delta,
            "units",
            array([s("new-unit")]),
        );
        assert_ne!(before, frontend_key(&config, "B", &[], &built));
        assert_ne!(
            before,
            frontend_key(
                &config,
                "B",
                &[json::obj([
                    ("symbol", s("B.export")),
                    ("classes", s("[i64]"))
                ])],
                &built
            )
        );
    }

    #[test]
    fn diff_passes_identifies_exact_diverging_modules() {
        let base = PassSummary {
            executable: PathBuf::from("a"),
            executable_sha256: "exe1".into(),
            main_ll_sha256: "main1".into(),
            module_digests: BTreeMap::from([
                ("alpha".into(), ("irA".into(), "cpkA".into())),
                ("beta".into(), ("irB".into(), "cpkB".into())),
            ]),
            compiled: 2,
            reused: 0,
            shared_reused: 0,
            objects_compiled: 2,
            objects_reused: 0,
            pgo_hash_mismatch_warnings: 0,
            frontend_usage: sys::ProcUsage::default(),
            clang_usage: sys::ProcUsage::default(),
            link_usage: sys::ProcUsage::default(),
            seconds: 1.0,
        };
        assert!(diff_passes(&base, &base).is_empty());

        let mut diverged = base.clone();
        diverged.executable_sha256 = "exe2".into();
        diverged
            .module_digests
            .insert("beta".into(), ("irB-changed".into(), "cpkB".into()));
        assert_eq!(
            diff_passes(&base, &diverged),
            vec!["beta (unit.ll differs)".to_string()]
        );
    }

    #[test]
    fn modules_manifest_roundtrips() {
        let tmp = sys::TempDir::new("cinch-modbuild-manifest-").unwrap();
        let path = tmp.path().join("modules.json");
        let mut digests = BTreeMap::new();
        digests.insert("A".into(), ("ir-a".into(), "layer-a".into()));
        digests.insert("B".into(), ("ir-b".into(), "layer-b".into()));
        write_modules_manifest(&path, "main-sha", &digests).unwrap();
        let (main, back) = read_modules_manifest(&path).unwrap();
        assert_eq!(main, "main-sha");
        assert_eq!(back, digests);
    }

    #[test]
    fn critical_path_weights_ranks_longest_downstream_chain_first() {
        // Diamond DAG:
        //   Root (10B) -> Heavy (200B) -> Leaf (50B)
        //   Root (10B) -> Light (20B)  -> Leaf (50B)
        //   Alone (90B)
        let pad = |header: &str, total: usize| {
            let mut s = header.to_string();
            while s.len() < total {
                s.push(' ');
            }
            s.into_bytes()
        };
        let sources = BTreeMap::from([
            ("Root.cinch".into(), pad("-- Root\n", 40)),
            (
                "Heavy.cinch".into(),
                pad("import Root\n", 200),
            ),
            (
                "Light.cinch".into(),
                pad("import Root\n", 50),
            ),
            (
                "Leaf.cinch".into(),
                pad("import Heavy\nimport Light\n", 60),
            ),
            ("Alone.cinch".into(), pad("-- Alone\n", 90)),
        ]);
        let graph = module_graph(sources).unwrap();
        let weights = critical_path_weights(&graph);
        assert_eq!(weights["Leaf"], 60);
        assert_eq!(weights["Heavy"], 260);
        assert_eq!(weights["Light"], 110);
        assert_eq!(weights["Root"], 300);
        assert_eq!(weights["Alone"], 90);
        assert!(weights["Root"] > weights["Heavy"]);
        assert!(weights["Heavy"] > weights["Light"]);
        assert!(weights["Light"] > weights["Alone"]);
    }

    #[test]
    fn priority_pool_runs_frontend_and_heavy_jobs_before_objects() {
        let pool = Pool::new(1);
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));

        // Block the single worker so all subsequent submissions queue up together.
        {
            let gate = gate.clone();
            pool.submit_priority(PRIORITY_FRONTEND, u64::MAX, move || {
                let (lock, cv) = &*gate;
                let mut open = lock.lock().unwrap();
                while !*open {
                    open = cv.wait(open).unwrap();
                }
            });
        }
        // Give the worker a moment to pick up the blocker job.
        while {
            let (lock, _) = &*pool.state;
            !lock.lock().unwrap().heap.is_empty()
        } {
            thread::yield_now();
        }

        let submit = |tier: u8, weight: u64, label: &'static str| {
            let order = order.clone();
            pool.submit_priority(tier, weight, move || {
                order.lock().unwrap().push(label);
            });
        };
        submit(PRIORITY_OBJECT, 100, "obj-small");
        submit(PRIORITY_OBJECT, 5000, "obj-large");
        submit(PRIORITY_FRONTEND, 200, "front-light");
        submit(PRIORITY_FRONTEND, 9000, "front-heavy");

        {
            let (lock, cv) = &*gate;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        }
        drop(pool);
        assert_eq!(
            *order.lock().unwrap(),
            vec!["front-heavy", "front-light", "obj-large", "obj-small"]
        );
    }
}
