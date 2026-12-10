//! Pure-Rust corpus runner helpers shared by stdlib CLI regression tests.
#![allow(dead_code)]

#[path = "cpk.rs"]
pub mod cpk;

use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

pub const COMPILER_HOST_STACK_BYTES: u64 = 64 * 1024 * 1024;

pub fn digest_file(path: &Path) -> String {
    let mut hasher = Sha256::new();
    let mut file = fs::File::open(path)
        .unwrap_or_else(|e| panic!("open {} for sha256: {e}", path.display()));
    io::copy(&mut file, &mut hasher).expect("hash file");
    format!("{:x}", hasher.finalize())
}

pub fn clang_bin() -> String {
    std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".to_owned())
}

pub fn run_cmd(argv: &[String], cwd: &Path, extra_env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .current_dir(cwd)
        .env("CARGO_BUILD_JOBS", "1")
        .env("RUST_TEST_THREADS", "1")
        .env("RUST_MIN_STACK", "67108864")
        .env("CINCH_STACK_SIZE", "64M");
    for &(k, v) in extra_env {
        cmd.env(k, v);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                let mut lim = libc::rlimit {
                    rlim_cur: 0,
                    rlim_max: 0,
                };
                if libc::getrlimit(libc::RLIMIT_STACK, &mut lim) == 0 {
                    let want = COMPILER_HOST_STACK_BYTES as libc::rlim_t;
                    let target = if lim.rlim_max == libc::RLIM_INFINITY {
                        want
                    } else {
                        want.min(lim.rlim_max)
                    };
                    if target > lim.rlim_cur {
                        lim.rlim_cur = target;
                        let _ = libc::setrlimit(libc::RLIMIT_STACK, &lim);
                    }
                }
                Ok(())
            });
        }
    }
    let output = cmd
        .output()
        .unwrap_or_else(|e| panic!("spawn {:?} in {}: {e}", argv, cwd.display()));
    if !output.status.success() {
        let mut diags = String::new();
        if let Ok(entries) = fs::read_dir(cwd) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|ext| ext == "diagnostics") {
                    if let Ok(text) = fs::read_to_string(&p) {
                        diags.push_str(&text);
                        diags.push('\n');
                    }
                }
            }
        }
        panic!(
            "command failed (exit {:?}): {:?}\nstdout:\n{}\nstderr:\n{}\ndiagnostics:\n{}",
            output.status.code(),
            argv,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
            diags
        );
    }
    output
}

pub fn corpus_emit_mode(compiler: &Path) -> &'static str {
    let dir = tempfile::tempdir().expect("probe tempdir");
    let output = Command::new(compiler)
        .args(["--emit-ir-only", "missing.cinch", "unused.ll"])
        .current_dir(dir.path())
        .output()
        .expect("probe native emit mode");
    match output.status.code() {
        Some(2) => "--emit-ir-only",
        Some(1) => "--emit-ir",
        other => panic!(
            "native emit-mode probe failed ({other:?}): {}",
            String::from_utf8_lossy(&output.stderr)
        ),
    }
}

pub fn initialize_rust_runtime(compiler: &Path, runtime: &Path, work: &Path) -> (PathBuf, Value) {
    let source = work.join("RuntimeInit.cinch");
    fs::write(
        &source,
        "-- | Initialize the current Rust compiler's normal host runtime build.\nmodule Main where\n  -- | Return successfully without depending on any fixture.\n  main :: Int\n  main = 0\n",
    )
    .expect("write RuntimeInit.cinch");
    let executable = work.join("runtime-initializer");
    let build_cmd = vec![
        compiler.to_string_lossy().into_owned(),
        "build".to_owned(),
        source.to_string_lossy().into_owned(),
        "-o".to_owned(),
        executable.to_string_lossy().into_owned(),
    ];
    let built = run_cmd(&build_cmd, work, &[]);
    let initialized = run_cmd(
        &[executable.to_string_lossy().into_owned()],
        work,
        &[
            ("CINCH_HEAP_LIMIT", "32M"),
            ("CINCH_STACK_SIZE", "8M"),
            ("CINCH_LEAK_CHECK", "1"),
            ("CINCH_RC_DEBUG", "0"),
        ],
    );
    let init_stderr = String::from_utf8_lossy(&initialized.stderr).into_owned();
    assert!(
        init_stderr.contains("leaked=0"),
        "runtime initializer omitted zero-leak evidence: {init_stderr}"
    );
    assert!(
        runtime.is_file(),
        "normal Rust build did not produce the expected host archive: {}",
        runtime.display()
    );
    let snapshot = work.join("host-runtime.a");
    let archive_sha256 = copy_locked_runtime(runtime, &snapshot);
    let snapshot_sha256 = digest_file(&snapshot);
    assert_eq!(
        snapshot_sha256, archive_sha256,
        "host runtime changed while being captured"
    );
    let meta = json!({
        "command": build_cmd,
        "archive_path": runtime.to_string_lossy(),
        "archive_sha256": archive_sha256,
        "snapshot_sha256": snapshot_sha256,
        "initializer_source_sha256": digest_file(&source),
        "initializer_executable_sha256": digest_file(&executable),
        "build_stdout": String::from_utf8_lossy(&built.stdout),
        "build_stderr": String::from_utf8_lossy(&built.stderr),
        "run_stdout": String::from_utf8_lossy(&initialized.stdout),
        "run_stderr": init_stderr,
    });
    (snapshot, meta)
}

#[cfg(unix)]
fn copy_locked_runtime(runtime: &Path, snapshot: &Path) -> String {
    use std::os::fd::AsRawFd;
    let lock_path = runtime
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."))
        .join(".cinch-runtime.lock");
    let lock_file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&lock_path)
        .unwrap_or_else(|e| panic!("open runtime lock {}: {e}", lock_path.display()));
    unsafe {
        libc::flock(lock_file.as_raw_fd(), libc::LOCK_SH);
    }
    fs::copy(runtime, snapshot).expect("snapshot host runtime");
    let sha = digest_file(runtime);
    unsafe {
        libc::flock(lock_file.as_raw_fd(), libc::LOCK_UN);
    }
    sha
}

#[cfg(not(unix))]
fn copy_locked_runtime(runtime: &Path, snapshot: &Path) -> String {
    fs::copy(runtime, snapshot).expect("snapshot host runtime");
    digest_file(runtime)
}

pub fn run_normal_and_poison_profiles(exe: &Path, cwd: &Path) -> Vec<Value> {
    let mut profiles = Vec::with_capacity(2);
    for (poison, heap) in [("0", "32M"), ("1", "256M")] {
        let out = run_cmd(
            &[exe.to_string_lossy().into_owned()],
            cwd,
            &[
                ("CINCH_LEAK_CHECK", "1"),
                ("CINCH_RC_DEBUG", poison),
                ("CINCH_HEAP_LIMIT", heap),
                ("CINCH_STACK_SIZE", "8M"),
            ],
        );
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(
            stderr.contains("leaked=0"),
            "missing zero-leak evidence (poison={poison}, heap={heap}): {stderr}"
        );
        profiles.push(json!({
            "poison": poison,
            "heap": heap,
            "stack": "8M",
            "stdout": stdout,
            "stderr": stderr,
        }));
    }
    profiles
}

pub fn source_closure(
    repo: &Path,
    entry: &str,
    overrides: &BTreeMap<String, PathBuf>,
) -> (BTreeMap<String, PathBuf>, Vec<String>) {
    let prelude = repo.join("seed/prelude");
    let pkg_text =
        fs::read_to_string(prelude.join("package.toml")).expect("read package.toml");
    let pkg: Value =
        cinch::manifest::parse_manifest_json(&pkg_text).expect("parse package.toml");
    let embedded: HashSet<String> = pkg["modules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            m["name"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| {
                    m["path"]
                        .as_str()
                        .map(|p| p.strip_suffix(".cinch").unwrap_or(p).to_owned())
                })
        })
        .collect();
    let import_re = Regex::new(r"(?m)^\s*import\s+([A-Z][\w.]*)").unwrap();
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();

    fn visit(
        text: &str,
        prelude: &Path,
        embedded: &HashSet<String>,
        overrides: &BTreeMap<String, PathBuf>,
        import_re: &Regex,
        found: &mut BTreeMap<String, PathBuf>,
    ) {
        for caps in import_re.captures_iter(text) {
            let name = &caps[1];
            if embedded.contains(name) || found.contains_key(name) {
                continue;
            }
            let path = overrides
                .get(name)
                .cloned()
                .unwrap_or_else(|| prelude.join(format!("{}.cinch", name.replace('.', "/"))));
            assert!(
                path.exists(),
                "missing source dependency {name} at {}",
                path.display()
            );
            let contents = fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
            found.insert(name.to_owned(), path);
            visit(&contents, prelude, embedded, overrides, import_re, found);
        }
    }

    visit(entry, &prelude, &embedded, overrides, &import_re, &mut found);
    for key in overrides.keys() {
        assert!(
            found.contains_key(key),
            "source override must name reachable module: {key}"
        );
    }

    let mut ordered = Vec::with_capacity(found.len());
    let mut visited = BTreeSet::new();

    fn topo(
        name: &str,
        found: &BTreeMap<String, PathBuf>,
        import_re: &Regex,
        visited: &mut BTreeSet<String>,
        ordered: &mut Vec<String>,
    ) {
        if !visited.insert(name.to_owned()) {
            return;
        }
        let text = fs::read_to_string(&found[name]).expect("read closure module");
        for caps in import_re.captures_iter(&text) {
            let dep = &caps[1];
            if found.contains_key(dep) {
                topo(dep, found, import_re, visited, ordered);
            }
        }
        ordered.push(name.to_owned());
    }

    for name in found.keys() {
        topo(name, &found, &import_re, &mut visited, &mut ordered);
    }
    (found, ordered)
}

pub fn list_of(values: &[String]) -> String {
    let mut out = String::from("Nil");
    for value in values.iter().rev() {
        out = format!("(Cons {value} {out})");
    }
    out
}

pub fn cinch_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 || (c as u32) == 127 => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn hex_decode(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0, "odd hex length");
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn cinch_byte_literal(hex: &str) -> String {
    let data = hex_decode(hex);
    match std::str::from_utf8(&data) {
        Ok(s) => format!("(string-to-bytes {})", cinch_literal(s)),
        Err(_) => {
            let items: Vec<String> = data.iter().map(|b| b.to_string()).collect();
            format!("(bytes-from-list {})", list_of(&items))
        }
    }
}

pub fn fixture_name(index: usize) -> String {
    let hi = (b'a' + (index / 26) as u8) as char;
    let lo = (b'a' + (index % 26) as u8) as char;
    format!("fixture-{hi}{lo}")
}

pub fn extract_target_triple(ir: &str) -> Option<String> {
    let re = Regex::new(r#"(?m)^target triple = "([^"]+)""#).unwrap();
    re.captures(ir).map(|c| c[1].to_owned())
}

/// Internalize all definitions and globals from a probe `emit-ir` module so a C fixture
/// can link against its trampoline without colliding with the consumer's symbols.
pub fn internalize_probe_ir(ir: &str, main_rename: &str) -> String {
    let mut out = String::with_capacity(ir.len() + 256);
    for line in ir.lines() {
        if line.starts_with("@llvm.global_ctors = ") {
            continue;
        }
        if line.starts_with("define ") && !line.starts_with("define internal ") {
            let rewritten = format!("define internal {}", &line["define ".len()..]);
            let rewritten = rewritten.replace(
                "define internal i32 @main(",
                &format!("define internal i32 @{main_rename}("),
            );
            out.push_str(&rewritten);
            out.push('\n');
            continue;
        }
        if line.starts_with('@') {
            if let Some(eq_pos) = global_def_eq_pos(line) {
                let rhs = &line[eq_pos + 3..];
                let has_linkage = rhs.starts_with("private ")
                    || rhs.starts_with("internal ")
                    || rhs.starts_with("external ")
                    || rhs.starts_with("appending ")
                    || rhs.starts_with("unnamed_addr ");
                if !has_linkage {
                    out.push_str(&line[..eq_pos + 3]);
                    out.push_str("internal ");
                    out.push_str(rhs);
                    out.push('\n');
                    continue;
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn global_def_eq_pos(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    if bytes.first() != Some(&b'@') {
        return None;
    }
    let idx = if bytes.get(1) == Some(&b'"') {
        let mut i = 2;
        while i < bytes.len() && bytes[i] != b'"' {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        i + 1
    } else {
        let mut i = 1;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || b"_.$#-".contains(&bytes[i]))
        {
            i += 1;
        }
        i
    };
    if line[idx..].starts_with(" = ") {
        Some(idx)
    } else {
        None
    }
}

/// Find the emitted LLVM definition for a probe function (exact name or `.sp*` / `.llvm` specialization)
/// and return `(symbol, return_type, param_types)`.
pub fn find_probe_fn(ir: &str, base: &str) -> (String, String, Vec<String>) {
    let re = Regex::new(r#"^define internal (?:range\([^)]*\)\s+)?(\S+) @"([^"]+)"\(([^)]*)\)"#).unwrap();
    let mut exact: Option<(String, String, Vec<String>)> = None;
    let mut specialized: Option<(String, String, Vec<String>)> = None;
    let prefix = format!("{base}.");
    for line in ir.lines() {
        let Some(caps) = re.captures(line) else {
            continue;
        };
        let ret = caps[1].to_owned();
        let sym = caps[2].to_owned();
        let params: Vec<String> = caps[3]
            .split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| p.split_whitespace().next().unwrap().to_owned())
            .collect();
        if sym == base {
            exact = Some((sym, ret, params));
            break;
        }
        if sym.starts_with(&prefix) && specialized.is_none() {
            specialized = Some((sym, ret, params));
        }
    }
    exact.or(specialized).unwrap_or_else(|| {
        panic!("missing emitted probe function for {base} in probe IR")
    })
}

pub struct PreparedFrontend {
    pub label: &'static str,
    pub compiler: PathBuf,
    pub runtime: PathBuf,
    pub native_snap: Option<PathBuf>,
    pub provider: Option<PathBuf>,
    pub provider_target: Option<String>,
    pub emit_mode: &'static str,
    pub identity: Value,
    pub runtime_init: Option<Value>,
}

impl PreparedFrontend {
    pub fn prepare_rust(compiler: PathBuf, runtime: &Path, work: &Path) -> Self {
        let (snapshot, init_meta) = initialize_rust_runtime(&compiler, runtime, work);
        let identity = json!({
            "compiler": compiler.to_string_lossy(),
            "compiler_sha256": digest_file(&compiler),
            "runtime": snapshot.to_string_lossy(),
            "runtime_sha256": digest_file(&snapshot),
            "compile_rc_debug": false,
        });
        Self {
            label: "rust",
            compiler,
            runtime: snapshot,
            native_snap: None,
            provider: None,
            provider_target: None,
            emit_mode: "emit-ir",
            identity,
            runtime_init: Some(init_meta),
        }
    }

    pub fn prepare_native(snapshot: &Path, compile_rc_debug: bool) -> Self {
        let snap = snapshot.canonicalize().expect("canonicalize native snapshot");
        let compiler = snap.join("cinch");
        let runtime = snap.join("libcinchruntime.a");
        let objects_path = snap.join("base-objects.json");
        let cpk_path = snap.join("base.cpk");
        let cfg: Value = serde_json::from_slice(&fs::read(&objects_path).expect("read base-objects.json"))
            .expect("parse base-objects.json");
        let provider = PathBuf::from(cfg["object"].as_str().expect("provider object path"));
        let provider_target = cfg["target"].as_str().map(str::to_owned);
        let provider_sha = digest_file(&provider);
        assert_eq!(
            Some(provider_sha.as_str()),
            cfg["object_sha256"].as_str(),
            "provider hash disagrees with base-objects.json"
        );
        let emit_mode = corpus_emit_mode(&compiler);
        let identity = json!({
            "compiler": compiler.to_string_lossy(),
            "compiler_sha256": digest_file(&compiler),
            "runtime": runtime.to_string_lossy(),
            "runtime_sha256": digest_file(&runtime),
            "compile_rc_debug": compile_rc_debug,
            "base.cpk": digest_file(&cpk_path),
            "base-objects.json": digest_file(&objects_path),
            "provider_sha256": provider_sha,
        });
        Self {
            label: "native",
            compiler,
            runtime,
            native_snap: Some(snap),
            provider: Some(provider),
            provider_target,
            emit_mode,
            identity,
            runtime_init: None,
        }
    }

    pub fn emit_ir_command(
        &self,
        main_path: &Path,
        bundle_path: &Path,
        ir_path: &Path,
        rc_debug: bool,
        with_interfaces: bool,
    ) -> Vec<String> {
        if let Some(snap) = &self.native_snap {
            let mode = if with_interfaces {
                "--emit-ir-with-interfaces"
            } else {
                self.emit_mode
            };
            let mut cmd = vec![self.compiler.to_string_lossy().into_owned(), mode.to_owned()];
            if rc_debug {
                cmd.push("--rc-debug".to_owned());
            }
            cmd.extend([
                "--interfaces".to_owned(),
                snap.join("base.cpk").to_string_lossy().into_owned(),
                "--objects".to_owned(),
                snap.join("base-objects.json").to_string_lossy().into_owned(),
                bundle_path.to_string_lossy().into_owned(),
                ir_path.to_string_lossy().into_owned(),
            ]);
            cmd
        } else {
            vec![
                self.compiler.to_string_lossy().into_owned(),
                "emit-ir".to_owned(),
                main_path.to_string_lossy().into_owned(),
                "-o".to_owned(),
                ir_path.to_string_lossy().into_owned(),
            ]
        }
    }

    pub fn compile_link_and_run_case(
        &self,
        work: &Path,
        case_name: &str,
        extra_objects: &[&Path],
        opt: u8,
        rc_debug: bool,
    ) -> Value {
        let main_path = work.join("Main.cinch");
        let bundle_path = work.join("bundle.source");
        let ir = work.join(format!("{}-{case_name}.ll", self.label));
        let exe = work.join(format!("{}-{case_name}", self.label));
        let command = self.emit_ir_command(&main_path, &bundle_path, &ir, rc_debug, false);
        let started = Instant::now();
        let emitted = run_cmd(&command, work, &[]);
        let compile_seconds = started.elapsed().as_secs_f64();
        let ir_text = fs::read_to_string(&ir).expect("read emitted IR");
        let triple = extract_target_triple(&ir_text)
            .or_else(|| self.provider_target.clone())
            .unwrap_or_else(|| "unspecified".to_owned());
        let clang = clang_bin();
        let mut link = vec![
            clang,
            format!("-O{opt}"),
            format!("--target={triple}"),
            ir.to_string_lossy().into_owned(),
        ];
        for obj in extra_objects {
            link.push(obj.to_string_lossy().into_owned());
        }
        if let Some(provider) = &self.provider {
            link.push(provider.to_string_lossy().into_owned());
        }
        link.extend([
            self.runtime.to_string_lossy().into_owned(),
            "-ldl".to_owned(),
            "-lpthread".to_owned(),
            "-lm".to_owned(),
            "-o".to_owned(),
            exe.to_string_lossy().into_owned(),
        ]);
        run_cmd(&link, work, &[]);
        let profiles = run_normal_and_poison_profiles(&exe, work);
        json!({
            "frontend": self.label,
            "case": case_name,
            "command": command,
            "compile_seconds": compile_seconds,
            "stdout": String::from_utf8_lossy(&emitted.stdout),
            "stderr": String::from_utf8_lossy(&emitted.stderr),
            "target": triple,
            "ir_sha256": digest_file(&ir),
            "executable_sha256": digest_file(&exe),
            "profiles": profiles,
        })
    }
}

/// Extract a module's checked interface JSON document from either a loose `.cinchif` file
/// or a packed `.cpk` package.
pub fn read_interface_document(cinchif_path: &Path, cpk_path: &Path, module: &str) -> Value {
    if cinchif_path.is_file() {
        return serde_json::from_slice(&fs::read(cinchif_path).expect("read .cinchif"))
            .expect("parse .cinchif");
    }
    let bytes = fs::read(cpk_path)
        .unwrap_or_else(|e| panic!("read packed interface {}: {e}", cpk_path.display()));
    let pkg = cpk::PackedInterfaces::open(&bytes)
        .unwrap_or_else(|e| panic!("open packed interface {}: {e}", cpk_path.display()));
    pkg.documents()
        .expect("decode packed documents")
        .into_iter()
        .find(|(name, _, _)| name == module)
        .map(|(_, _, doc)| doc)
        .unwrap_or_else(|| panic!("missing module {module} in {}", cpk_path.display()))
}
