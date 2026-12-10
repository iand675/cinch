//! Read-only source freezing and reproducible public Base32 pipeline measurements.
use cinch_bootstrap::{json::{self, Json}, sha256::{self, Sha256}, sys::{self, TempDir}, toml};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{self, Read}, path::{Path, PathBuf}, process::{Command, Stdio}, thread, time::{Duration, Instant}};

pub const SOURCE: &str = include_str!("driver.cinch");
pub const WORKLOADS: &[&str] = &["encode-bytes", "decode-bytes", "custom-encode", "custom-decode", "legacy-encode", "legacy-decode", "stream-encode64", "stream-decode64", "append-encode", "append-decode", "into-encode", "into-decode"];
pub type Result<T, E = String> = std::result::Result<T, E>;
#[derive(Debug, PartialEq, Eq)]
pub struct FrozenSource { pub path: PathBuf, pub bytes: Vec<u8> }
pub type FrozenClosure = BTreeMap<String, FrozenSource>;

// Match the former runner's `^\s*import\s+([A-Z][\w.]*)` admission,
// including lowercase dotted suffixes and whitespace spanning a newline.
fn source_imports(source: &str) -> Vec<String> {
    let mut imports = Vec::new();
    for start in std::iter::once(0).chain(source.match_indices('\n').map(|(at, _)| at + 1)) {
        let Some(rest) = source[start..].trim_start().strip_prefix("import") else { continue; };
        if !rest.starts_with(char::is_whitespace) { continue; }
        let name = rest.trim_start();
        if !name.as_bytes().first().is_some_and(u8::is_ascii_uppercase) { continue; }
        let end = name.char_indices().find(|(_, c)| !(c.is_alphanumeric() || *c == '_' || *c == '.')).map_or(name.len(), |(at, _)| at);
        imports.push(name[..end].to_owned());
    }
    imports
}

/// The returned bytes are the only bytes used for compilation and source hashes.
pub fn frozen_closure(entry: &str, source_root: &Path, overrides: &BTreeMap<String, PathBuf>) -> Result<FrozenClosure> {
    frozen_closure_with_reader(entry, source_root, overrides, |path| fs::read(path))
}

/// Injectable source reader for observing I/O; the manifest is read separately.
/// A module is inserted before following imports, so cyclic imports are read once.
pub fn frozen_closure_with_reader<F>(entry: &str, source_root: &Path, overrides: &BTreeMap<String, PathBuf>, mut read: F) -> Result<FrozenClosure>
where F: FnMut(&Path) -> io::Result<Vec<u8>> {
    let manifest = read_toml(&source_root.join("package.toml"))?;
    let modules = manifest.get("modules").and_then(Json::as_array).ok_or("base package has no modules array")?;
    let mut embedded = BTreeSet::new();
    for module in modules {
        let name = module.get_str("name").or_else(|| module.get_str("path").map(|p| p.strip_suffix(".cinch").unwrap_or(p))).ok_or("base package module has no name")?;
        embedded.insert(name.to_owned());
    }
    fn visit<F>(imports: Vec<String>, root: &Path, overrides: &BTreeMap<String, PathBuf>, embedded: &BTreeSet<String>, found: &mut FrozenClosure, read: &mut F) -> Result<()>
    where F: FnMut(&Path) -> io::Result<Vec<u8>> {
        for name in imports {
            if embedded.contains(&name) || found.contains_key(&name) { continue; }
            let path = overrides.get(&name).cloned().unwrap_or_else(|| root.join(format!("{}.cinch", name.replace('.', "/"))));
            let bytes = read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let text = std::str::from_utf8(&bytes).map_err(|e| format!("decode {}: {e}", path.display()))?;
            // Parse imports before moving the frozen bytes, without rereading the source.
            let imports = source_imports(text);
            found.insert(name, FrozenSource { path: sys::resolve_path(&path), bytes });
            visit(imports, root, overrides, embedded, found, read)?;
        }
        Ok(())
    }
    let mut found = BTreeMap::new();
    visit(source_imports(entry), source_root, overrides, &embedded, &mut found, &mut read)?;
    let unused: Vec<_> = overrides.keys().filter(|name| !found.contains_key(*name)).collect();
    if !unused.is_empty() { return Err(format!("source overrides must name reachable source-distributed modules: {unused:?}")); }
    Ok(found)
}

fn text(value: impl ToString) -> Json { Json::Str(value.to_string()) }
fn number(value: usize) -> Json { Json::Int(value as i128) }
fn object(pairs: impl IntoIterator<Item = (&'static str, Json)>) -> Json { json::obj(pairs) }
fn read_json(path: &Path) -> Result<Json> {
    json::parse(&fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?).map_err(|e| format!("parse {}: {e}", path.display()))
}
fn read_toml(path: &Path) -> Result<Json> {
    toml::read_file(path)
}
fn hash(path: &Path) -> Result<String> { sha256::file_hash(path).map_err(|e| format!("hash {}: {e}", path.display())) }
fn write(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> { fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display())) }
fn save_json(path: &Path, doc: &Json) -> Result<()> {
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    write(path, format!("{}\n", doc.to_python_default()))
}
fn source_digest(root: &Path, mut paths: Vec<PathBuf>) -> Result<String> {
    paths.sort();
    let mut digest = Sha256::new();
    for path in paths {
        let relative = path.strip_prefix(root).map_err(|e| e.to_string())?;
        digest.update(relative.to_string_lossy().as_bytes()); digest.update(b"\0");
        digest.update(&fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?); digest.update(b"\0");
    }
    Ok(digest.hexdigest())
}
fn rust_sources(root: &Path) -> Result<Vec<PathBuf>> {
    Ok(sys::walk_files(root).map_err(|e| e.to_string())?.into_iter().filter(|p| p.extension().is_some_and(|e| e == "rs")).collect())
}

/// Run a bounded process while draining both pipes to avoid output backpressure.
fn command(mut cmd: Command, seconds: u64) -> Result<std::process::Output> {
    let description = format!("{cmd:?}");
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("{description}: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("missing stdout pipe")?;
    let mut stderr = child.stderr.take().ok_or("missing stderr pipe")?;
    let out = thread::spawn(move || { let mut bytes = Vec::new(); stdout.read_to_end(&mut bytes).map(|_| bytes) });
    let err = thread::spawn(move || { let mut bytes = Vec::new(); stderr.read_to_end(&mut bytes).map(|_| bytes) });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if start.elapsed() < Duration::from_secs(seconds) => thread::sleep(Duration::from_millis(10)),
            Ok(None) => { let _ = child.kill(); let _ = child.wait(); break Err(format!("{description}: timed out after {seconds}s")); },
            Err(e) => { let _ = child.kill(); let _ = child.wait(); break Err(format!("{description}: {e}")); }
        }
    };
    let stdout = out.join().map_err(|_| "stdout reader panicked")?.map_err(|e| e.to_string())?;
    let stderr = err.join().map_err(|_| "stderr reader panicked")?.map_err(|e| e.to_string())?;
    let status = status?;
    if !status.success() { return Err(format!("{description}: {status}\n{}\n{}", String::from_utf8_lossy(&stdout), String::from_utf8_lossy(&stderr))); }
    Ok(std::process::Output { status, stdout, stderr })
}
fn environment(cmd: &mut Command, compare: bool) {
    cmd.env("CINCH_RC_DEBUG", "0").env("CINCH_STACK_SIZE", "8M");
    if compare { cmd.env("CINCH_HEAP_LIMIT", "32M").env("CINCH_LEAK_CHECK", "1"); }
    else { cmd.env("GOCACHE", "/tmp/cinch-go-base32-bench-cache").env("GOTELEMETRY", "off").env("GOMAXPROCS", "1").env("CINCH_HEAP_LIMIT", "256M"); }
}
#[cfg(target_os = "linux")]
fn pin_cpu(cpu: usize) -> Result<()> {
    extern "C" { fn sched_setaffinity(pid: i32, size: usize, mask: *const u8) -> i32; }
    // Linux permits dynamically sized masks; retain at least glibc's CPU_SETSIZE.
    let mut mask = vec![0u8; 128.max(cpu / 8 + 1)]; mask[cpu / 8] |= 1 << (cpu % 8);
    if unsafe { sched_setaffinity(0, mask.len(), mask.as_ptr()) } != 0 { return Err(format!("set CPU affinity: {}", io::Error::last_os_error())); }
    Ok(())
}
#[cfg(not(target_os = "linux"))]
fn pin_cpu(_cpu: usize) -> Result<()> { Err("CPU affinity requires Linux (as did the original benchmark runner)".into()) }

#[derive(Debug)]
struct Options {
    compare: bool, compiler: Option<PathBuf>, compiler_snapshot: Option<PathBuf>, source_root: PathBuf,
    overrides: BTreeMap<String, PathBuf>, reference_go: PathBuf, artifacts: Option<PathBuf>, output: Option<PathBuf>,
    build_only: bool, measure_only: bool, cpu: usize, sizes: Vec<usize>, iterations: usize, samples: usize,
    workloads: Vec<String>, before: Option<PathBuf>, after: Option<PathBuf>, allowed: Vec<String>,
}
fn parse(args: Vec<String>, root: &Path) -> Result<Options> {
    let compare = args.first().is_some_and(|a| a == "compare");
    let mut opts = Options { compare, compiler: None, compiler_snapshot: None, source_root: root.join("seed/prelude"), overrides: BTreeMap::new(), reference_go: "/tmp/cinch-go-current/go/bin/go".into(), artifacts: None, output: None, build_only: false, measure_only: false, cpu: 0, sizes: if compare { vec![32,16384,65536] } else { vec![32,1024,16384] }, iterations: 64, samples: if compare { 7 } else { 5 }, workloads: if compare { vec!["stream-decode64".into(), "encode-bytes".into(), "decode-bytes".into()] } else { WORKLOADS.iter().map(|s| (*s).into()).collect() }, before: None, after: None, allowed: vec!["Effect.Base32".into()] };
    let mut at = usize::from(compare);
    while at < args.len() {
        let token = &args[at];
        let (flag, inline) = token.split_once('=').map_or((token.as_str(), None), |(a,b)| (a,Some(b)));
        at += 1;
        if flag == "--build-only" || flag == "--measure-only" {
            if compare || inline.is_some() { return Err(format!("unexpected option: {token}")); }
            if flag == "--build-only" { opts.build_only = true; } else { opts.measure_only = true; } continue;
        }
        let list = matches!(flag, "--sizes" | "--workloads" | "--allowed-source");
        let mut values = Vec::new();
        if let Some(value) = inline { values.push(value.to_owned()); }
        else if list {
            while at < args.len() && !args[at].starts_with("--") { values.push(args[at].clone()); at += 1; }
        } else if at < args.len() && !args[at].starts_with("--") { values.push(args[at].clone()); at += 1; }
        if values.is_empty() { return Err(format!("{flag} requires a value")); }
        let value = &values[0];
        let path = || sys::resolve_path(Path::new(value));
        let integer = || value.parse::<usize>().map_err(|_| format!("{flag} requires a nonnegative integer"));
        match flag {
            "--compiler" if !compare => opts.compiler = Some(path()),
            "--compiler-snapshot" if !compare => opts.compiler_snapshot = Some(path()),
            "--source-root" if !compare => opts.source_root = path(),
            "--source-override" if !compare => {
                let (name, path) = value.split_once('=').ok_or("source overrides must be unique MODULE=PATH pairs")?;
                if opts.overrides.insert(name.to_owned(), sys::resolve_path(Path::new(path))).is_some() { return Err("source overrides must be unique MODULE=PATH pairs".into()); }
            },
            "--reference-go" if !compare => opts.reference_go = path(),
            "--artifacts" if !compare => opts.artifacts = Some(path()),
            "--before" if compare => opts.before = Some(path()),
            "--after" if compare => opts.after = Some(path()),
            "--allowed-source" if compare => opts.allowed = values,
            "--output" => opts.output = Some(path()),
            "--cpu" => opts.cpu = integer()?,
            "--iterations" => opts.iterations = integer()?,
            "--samples" => opts.samples = integer()?,
            "--sizes" => opts.sizes = values.iter().map(|s| s.parse::<usize>().map_err(|_| "sizes must be nonnegative integers".to_owned())).collect::<Result<_>>()?,
            "--workloads" => { if let Some(name) = values.iter().find(|s| !WORKLOADS.contains(&s.as_str())) { return Err(format!("unknown workload: {name}")); } opts.workloads = values; },
            _ => return Err(format!("unexpected option: {flag}")),
        }
    }
    if opts.build_only && opts.measure_only { return Err("select at most one build/measure mode".into()); }
    if opts.measure_only && (!opts.overrides.is_empty() || opts.compiler_snapshot.is_some()) { return Err("source/compiler provenance options apply when compiling new frozen artifacts".into()); }
    if opts.iterations == 0 || opts.samples == 0 { return Err("sizes must be nonnegative; samples and iterations must be positive".into()); }
    if opts.output.is_none() { return Err("--output is required".into()); }
    if compare { if opts.before.is_none() || opts.after.is_none() { return Err("--before and --after are required".into()); } }
    else if opts.artifacts.is_none() || (!opts.measure_only && opts.compiler.is_none()) { return Err("--artifacts is required; --compiler is required to build".into()); }
    Ok(opts)
}

fn build(root: &Path, opts: &Options, artifacts: &Path) -> Result<Json> {
    let compiler = opts.compiler.as_ref().ok_or("--compiler is required to build")?;
    let source_root = sys::resolve_path(&opts.source_root);
    let closure = frozen_closure(SOURCE, &source_root, &opts.overrides)?;
    let snapshots = artifacts.join("sources"); fs::create_dir_all(&snapshots).map_err(|e| e.to_string())?;
    let compiler_hash = hash(compiler)?;
    let provenance = if let Some(path) = &opts.compiler_snapshot {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let provenance = json::parse(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if provenance.get_str("compiler_sha256") != Some(compiler_hash.as_str()) { return Err("compiler snapshot does not identify the selected compiler binary".into()); }
        write(&artifacts.join("compiler-snapshot.json"), &bytes)?; provenance
    } else { Json::Null };
    {
        let work = TempDir::new("cinch-base32-bench-").map_err(|e| e.to_string())?;
        let frozen = work.path().join("compiler"); fs::copy(compiler, &frozen).map_err(|e| e.to_string())?;
        sys::set_mode(&frozen, 0o755).map_err(|e| e.to_string())?;
        if hash(&frozen)? != compiler_hash { return Err("compiler binary changed while freezing it".into()); }
        for (name, source) in &closure { write(&work.path().join(format!("{name}.cinch")), &source.bytes)?; write(&snapshots.join(format!("{name}.cinch")), &source.bytes)?; }
        let main = work.path().join("Main.cinch"); write(&main, SOURCE)?;
        let mut cmd = Command::new(frozen); cmd.arg("build").arg(main).arg("-o").arg(artifacts.join("bench")).args(["--opt-level", "2", "--rc-debug"]).current_dir(work.path()); command(cmd, 600)?;
    }
    write(&artifacts.join("Main.cinch"), SOURCE)?;
    let reference = root.join("tooling/bench_base32_encoding_reference.go");
    let mut cmd = Command::new(&opts.reference_go); cmd.arg("build").arg("-o").arg(artifacts.join("reference")).arg(&reference); environment(&mut cmd, false); command(cmd, 120)?;
    let mut cmd = Command::new(std::env::var_os("CINCH_CLANG").unwrap_or_else(|| "clang".into())); cmd.args(["-O2", "-S", "-x", "ir"]).arg(artifacts.join("bench.ll")).arg("-o").arg(artifacts.join("bench.s")); command(cmd, 120)?;
    let mut compiler_paths = rust_sources(&root.join("seed/src"))?;
    compiler_paths.extend(["seed/Cargo.toml", "seed/Cargo.lock", "seed/build.rs"].map(|s| root.join(s)));
    let mut version = Command::new(&opts.reference_go); version.arg("version");
    Ok(object([
        ("description", text("Public Base32 pipelines with matched length/boundary checksums; immutable buffers and mutable reference allocations differ")),
        ("compiler_sha256", text(compiler_hash)), ("compiler_snapshot", provenance),
        ("compiler_source_sha256", text(source_digest(root, compiler_paths)?)),
        ("runtime_source_sha256", text(source_digest(root, rust_sources(&root.join("seed/runtime/src"))?)?)),
        ("driver_sha256", text(sha256::digest(SOURCE.as_bytes()))),
        ("sources", Json::Object(closure.iter().map(|(name,s)| (name.clone(), text(sha256::digest(&s.bytes)))).collect())),
        ("source_root", text(source_root.display())),
        ("source_paths", Json::Object(closure.iter().map(|(name,s)| (name.clone(), text(s.path.display()))).collect())),
        ("source_overrides", Json::Object(opts.overrides.iter().map(|(name,p)| (name.clone(), text(p.display()))).collect())),
        ("source_snapshots", text(snapshots.display())),
        ("runner_sha256", text(hash(&std::env::current_exe().map_err(|e| e.to_string())?)?)),
        ("opt_level", number(2)), ("rc_debug_capability", Json::Bool(true)),
        ("executable_sha256", text(hash(&artifacts.join("bench"))?)), ("llvm_sha256", text(hash(&artifacts.join("bench.ll"))?)),
        ("assembly_sha256", text(hash(&artifacts.join("bench.s"))?)), ("reference_source_sha256", text(hash(&reference)?)),
        ("reference_executable_sha256", text(hash(&artifacts.join("reference"))?)),
        ("reference_sdk", text(String::from_utf8(command(version, 120)?.stdout).map_err(|e| e.to_string())?.trim())),
        ("artifacts", text(artifacts.display())), ("results", Json::Array(Vec::new()))
    ]))
}

/// Verify retained identities immediately before measurement, including frozen source bytes.
pub fn verify_artifacts(artifacts: &Path, report: &Json, compare: bool) -> Result<()> {
    let files: &[(&str, &str)] = if compare { &[("bench", "executable_sha256"), ("bench.ll", "llvm_sha256"), ("bench.s", "assembly_sha256")] } else { &[("bench", "executable_sha256"), ("reference", "reference_executable_sha256"), ("bench.ll", "llvm_sha256")] };
    for (name, key) in files {
        if report.get_str(key) != Some(hash(&artifacts.join(name))?.as_str()) { return Err(format!("artifact changed: {name}")); }
    }
    let snapshots = Path::new(report.get_str("source_snapshots").ok_or("missing source_snapshots")?);
    for (name, expected) in report.get("sources").and_then(Json::as_object).ok_or("missing sources")? {
        if expected.as_str() != Some(hash(&snapshots.join(format!("{name}.cinch")))?.as_str()) { return Err(format!("frozen source changed: {name}")); }
    }
    Ok(())
}

/// Enforce the exact same compilation inputs and exactly the admitted source changes.
pub fn changed_sources(before: &Json, after: &Json, allowed: &[String]) -> Result<Vec<String>> {
    for key in ["compiler_sha256", "compiler_source_sha256", "runtime_source_sha256", "driver_sha256", "opt_level", "rc_debug_capability"] {
        match (before.get(key), after.get(key)) {
            (Some(a), Some(b)) if a == b => (),
            _ => return Err(format!("unmatched compilation input: {key}"))
        }
    }
    let before = before.get("sources").and_then(Json::as_object).ok_or("missing baseline sources")?;
    let after = after.get("sources").and_then(Json::as_object).ok_or("missing final sources")?;
    if !before.keys().eq(after.keys()) { return Err("source dependency closures differ".into()); }
    let changed: Vec<_> = before.iter().filter(|(name, value)| after.get(*name) != Some(*value)).map(|(name,_)| name.clone()).collect();
    let mut admitted = allowed.to_vec(); admitted.sort();
    if changed != admitted { return Err(format!("unexpected source changes: {changed:?}")); }
    Ok(changed)
}

/// Decode the exact two integer fields produced by the measured programs.
pub fn parse_sample(stdout: &[u8]) -> Result<(u128, i128)> {
    let text = std::str::from_utf8(stdout).map_err(|e| e.to_string())?;
    let fields: Vec<_> = text.split_whitespace().collect();
    if fields.len() != 2 { return Err(format!("expected elapsed/checksum pair: {text:?}")); }
    Ok((fields[0].parse().map_err(|_| "invalid elapsed nanoseconds")?, fields[1].parse().map_err(|_| "invalid checksum")?))
}
fn median(values: &mut [u128], iterations: usize) -> f64 {
    values.sort_unstable(); let mid = values.len()/2;
    let value = if values.len()%2 == 1 { values[mid] as f64 } else { (values[mid-1] as f64 + values[mid] as f64)/2.0 };
    value / iterations as f64
}
fn measure(opts: &Options, paths: [&Path;2], labels: [&str;2]) -> Result<Vec<Json>> {
    let mut rows = Vec::new();
    for workload in &opts.workloads {
        let mode = WORKLOADS.iter().position(|w| w == workload).ok_or("unknown workload")?;
        for &size in &opts.sizes {
            let mut samples = [Vec::new(), Vec::new()]; let mut checksums = BTreeSet::new();
            for index in 0..=opts.samples {
                for which in if index%2 == 0 { [0,1] } else { [1,0] } {
                    let mut cmd = Command::new(paths[which]); cmd.arg(mode.to_string()).arg(size.to_string()).arg(opts.iterations.to_string()); environment(&mut cmd, opts.compare);
                    let output = command(cmd, 180)?;
                    if opts.compare && !String::from_utf8_lossy(&output.stderr).contains("leaked=0") { return Err(format!("{}/{workload}/{size}: missing leaked=0\n{}", labels[which], String::from_utf8_lossy(&output.stderr))); }
                    let (elapsed, checksum) = parse_sample(&output.stdout)?; checksums.insert(checksum);
                    if index != 0 { samples[which].push(elapsed); }
                }
            }
            if checksums.len() != 1 { return Err(format!("checksum mismatch: {workload}/{size}: {checksums:?}")); }
            let sample_json = Json::Object((0..2).map(|i| (labels[i].to_owned(), Json::Array(samples[i].iter().map(|n| Json::Int(*n as i128)).collect()))).collect());
            let medians = [median(&mut samples[0], opts.iterations), median(&mut samples[1], opts.iterations)];
            let mut row = object([
                ("workload", text(workload)), (if opts.compare { "input_bytes" } else { "raw_input_bytes" }, number(size)),
                ("checksum", Json::Int(*checksums.first().ok_or("missing checksum")?)), ("samples_ns", sample_json),
                ("median_ns_per_operation", Json::Object((0..2).map(|i| (labels[i].to_owned(), Json::Float(medians[i]))).collect()))
            ]);
            if opts.compare {
                if medians[1] == 0.0 { return Err("cannot calculate before_over_after with zero final median".into()); }
                row.as_object_mut().ok_or("invalid row")?.insert("before_over_after".into(), Json::Float(medians[0]/medians[1]));
                println!("{workload} {size} {}", medians[0]/medians[1]);
            } else { println!("{workload} {size} {:?}", medians); }
            rows.push(row);
        }
    }
    Ok(rows)
}

/// CLI entry: benchmark by default, or `compare` for admitted A/B source changes.
pub fn run(args: Vec<String>) -> Result<()> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("cinch-base32-bench [compare] [OPTIONS]\nBenchmark: --compiler PATH --compiler-snapshot PATH --source-root PATH --source-override MODULE=PATH (repeatable) --reference-go PATH --artifacts PATH --build-only --measure-only\nCompare: --before PATH --after PATH --allowed-source MODULE...\nBoth: --output PATH --cpu N --sizes N... --iterations N --samples N --workloads NAME...\nWorkloads: {}", WORKLOADS.join(" ")); return Ok(());
    }
    let root = sys::find_repo_root(); let opts = parse(args, &root)?; pin_cpu(opts.cpu)?;
    let mut report = if opts.compare {
        let before_path = opts.before.as_ref().ok_or("missing --before")?; let after_path = opts.after.as_ref().ok_or("missing --after")?;
        let before = read_json(&before_path.join("metadata.json"))?; let after = read_json(&after_path.join("metadata.json"))?;
        let changed = changed_sources(&before, &after, &opts.allowed)?;
        verify_artifacts(before_path, &before, true)?; verify_artifacts(after_path, &after, true)?;
        let rows = measure(&opts, [&before_path.join("bench"), &after_path.join("bench")], ["before", "after"])?;
        object([
            ("description", text("Alternating retained public pipelines; compiler, driver, runtime and all unrelated library sources match")),
            ("inputs", object([("before", before), ("after", after)])),
            ("changed_sources", Json::Array(changed.into_iter().map(text).collect())),
            ("warmup_processes_per_case", number(1)), ("results", Json::Array(rows))
        ])
    } else {
        let artifacts = opts.artifacts.as_ref().ok_or("missing --artifacts")?;
        let metadata = artifacts.join("metadata.json");
        let mut report = if opts.measure_only { read_json(&metadata)? } else { let report = build(&root, &opts, artifacts)?; save_json(&metadata, &report)?; report };
        if opts.build_only { println!("Built frozen benchmark artifacts"); return Ok(()); }
        verify_artifacts(artifacts, &report, false)?;
        let rows = measure(&opts, [&artifacts.join("bench"), &artifacts.join("reference")], ["cinch", "reference"])?;
        let map = report.as_object_mut().ok_or("metadata must be an object")?;
        map.insert("timing".into(), text("runtime monotonic clock around operation loop; startup, configuration and preparation excluded")); map.insert("results".into(), Json::Array(rows)); report
    };
    let map = report.as_object_mut().ok_or("report must be an object")?;
    map.insert("cpu_affinity".into(), Json::Array(vec![number(opts.cpu)])); map.insert("iterations".into(), number(opts.iterations)); map.insert("samples".into(), number(opts.samples));
    save_json(opts.output.as_ref().ok_or("missing --output")?, &report)
}

#[cfg(test)]
mod cli_tests {
    use super::*;
    fn args(values: &[&str]) -> Vec<String> { values.iter().map(|s| (*s).to_owned()).collect() }
    #[test]
    fn former_cli_modes_and_admission_are_preserved() {
        let root = Path::new("/repo");
        let opts = parse(args(&["--compiler", "/compiler", "--artifacts", "/artifacts", "--output", "/out", "--sizes", "0", "32", "--workloads", "into-decode", "--source-override", "Text.Base32=/base", "--build-only"]), root).unwrap();
        assert_eq!(opts.sizes, [0,32]); assert_eq!(opts.workloads, ["into-decode"]); assert!(opts.build_only); assert_eq!(opts.overrides["Text.Base32"], Path::new("/base"));
        for extra in [vec!["--build-only", "--measure-only"], vec!["--measure-only", "--source-override", "Unused=/missing"], vec!["--iterations", "0"], vec!["--samples", "0"], vec!["--sizes", "-1"], vec!["--workloads", "missing"], vec!["--source-override", "A=/a", "--source-override", "A=/b"]] {
            let mut values = args(&["--compiler", "/compiler", "--artifacts", "/artifacts", "--output", "/out"]); values.extend(args(&extra)); assert!(parse(values, root).is_err());
        }
        let compare = parse(args(&["compare", "--before", "/before", "--after", "/after", "--output", "/out"]), root).unwrap(); assert_eq!(compare.samples, 7); assert_eq!(compare.allowed, ["Effect.Base32"]);
    }
    #[test]
    fn exact_process_output_and_medians() {
        assert_eq!(parse_sample(b"123 987\n").unwrap(), (123,987));
        assert!(parse_sample(b"1 2 3").is_err()); assert!(parse_sample(b"garbage 2").is_err());
        assert_eq!(median(&mut [9,3,5], 2), 2.5); assert_eq!(median(&mut [10,2,6,4], 2), 2.5);
    }
}
