//! Shared real-stage harness. Missing or inconsistent staged inputs are failures, never skips.
use std::{env, fs::{self, File}, path::{Path, PathBuf}, process::{Command, Stdio}, thread, time::{Duration, Instant}};
use cinch_bootstrap::{bootstrap::BootstrapContext, json::{self, Json}, stage_targets::selected_stage_inputs, sys::{self, TempDir}};
pub struct Suite { pub root: PathBuf, pub compiler: PathBuf, pub runtime: PathBuf, pub temp: TempDir, interfaces: PathBuf, objects: PathBuf }
pub struct Run { pub code: i32, pub stdout: String, pub stderr: String }
impl Run {
    pub fn code(&self, expected: i32) { assert_eq!(self.code, expected, "stdout:\n{}\nstderr:\n{}", self.stdout, self.stderr); }
    pub fn has(&self, expected: &str) { assert!(self.stdout.contains(expected), "missing {expected:?}: stdout:\n{}\nstderr:\n{}", self.stdout, self.stderr); }
    pub fn lacks(&self, forbidden: &str) { assert!(!self.stdout.contains(forbidden), "unexpected {forbidden:?}: {}", self.stdout); }
    pub fn json(&self) -> Json { json::parse(&self.stdout).unwrap_or_else(|e| panic!("{e}: {}", self.stdout)) }
}
pub fn run(command: &mut Command, directory: &Path, deadline: Duration) -> Run {
    let capture = TempDir::new("builtin-capture-").unwrap();
    let out = capture.path().join("stdout"); let err = capture.path().join("stderr");
    let mut child = command.current_dir(directory).stdin(Stdio::null()).stdout(File::create(&out).unwrap()).stderr(File::create(&err).unwrap()).spawn().unwrap();
    let start = Instant::now();
    let status = loop { if let Some(status) = child.try_wait().unwrap() { break status; } if start.elapsed() > deadline { let _ = child.kill(); let _ = child.wait(); panic!("command timed out: {command:?}\n{}\n{}", fs::read_to_string(&out).unwrap(), fs::read_to_string(&err).unwrap()); } thread::sleep(Duration::from_millis(10)); };
    Run { code: status.code().unwrap_or(-1), stdout: fs::read_to_string(out).unwrap(), stderr: fs::read_to_string(err).unwrap() }
}
impl Suite {
    pub fn new() -> Self {
        let root = env::var_os("CINCH_TEST_ROOT").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap());
        let build = env::var_os("CINCH_BOOTSTRAP_BUILD").map(PathBuf::from).unwrap_or_else(|| root.join("build/bootstrap"));
        let stage = build.join("stage3"); let compiler = stage.join("cinch");
        assert!(sys::is_executable(&compiler), "missing real Stage3 compiler {}; configure CINCH_BOOTSTRAP_BUILD explicitly for frozen artifacts", compiler.display());
        let mut ctx = BootstrapContext::from_env(); ctx.root = root.clone(); ctx.build = build;
        let receipt_bytes = fs::read(stage.join("stage.json")).unwrap();
        let receipt = json::parse_unique(std::str::from_utf8(&receipt_bytes).unwrap()).unwrap();
        let inputs = receipt.get("inputs").unwrap();
        let (interfaces, objects, object, runtime) = selected_stage_inputs(&ctx, 3, &stage, &compiler).expect("Stage3 inputs must match their frozen receipt");
        let temp = TempDir::new("builtin-suite-").unwrap();
        let package = temp.path().join("base.cpk"); let cfg = temp.path().join("objects.json");
        fs::write(&package, interfaces).unwrap();
        let mut configuration = json::parse_unique(std::str::from_utf8(&objects).unwrap()).unwrap();
        let metadata = PathBuf::from(configuration.get_str("metadata").unwrap());
        // Admit the source receipt, then copy and re-hash every consumed payload.
        // Commands never execute or link mutable files in another workspace.
        for (source, destination, expected) in [
            (&compiler, temp.path().join("cinch"), receipt.get_str("executable_sha256").unwrap()),
            (&object, temp.path().join("library.o"), configuration.get_str("object_sha256").unwrap()),
            (&metadata, temp.path().join("provider.cpk"), configuration.get_str("metadata_sha256").unwrap()),
            (&runtime, temp.path().join("libcinchruntime.a"), inputs.get_str("runtime_archive_sha256").unwrap()),
        ] {
            fs::copy(source, &destination).unwrap();
            assert_eq!(cinch_bootstrap::sha256::file_hash(&destination).unwrap(), expected, "staged input changed while freezing {}", source.display());
        }
        assert_eq!(cinch_bootstrap::sha256::file_hash(&package).unwrap(), inputs.get_str("interface_set_sha256").unwrap());
        assert_eq!(cinch_bootstrap::sha256::digest(&objects), inputs.get_str("object_configuration_sha256").unwrap());
        let fields = configuration.as_object_mut().unwrap();
        fields.insert("object".into(), Json::Str(temp.path().join("library.o").to_string_lossy().into_owned()));
        fields.insert("metadata".into(), Json::Str(temp.path().join("provider.cpk").to_string_lossy().into_owned()));
        fs::write(&cfg, configuration.to_canonical()).unwrap();
        fs::write(temp.path().join("origin-stage.json"), receipt_bytes).unwrap();
        let compiler = temp.path().join("cinch"); let runtime = temp.path().join("libcinchruntime.a");
        Self { root, compiler, runtime, temp, interfaces: package, objects: cfg }
    }
    pub fn path(&self, name: &str) -> PathBuf { self.temp.path().join(name) }
    pub fn source(&self, name: &str, source: &str) -> PathBuf { let path = self.path(name); fs::write(&path, source).unwrap(); path }
    pub fn run(&self, flags: &[&str], subcommand: &str, args: &[&str], source: &Path, prefix: &str) -> Run {
        let mut command = Command::new(&self.compiler); command.arg("--interfaces").arg(&self.interfaces).arg("--objects").arg(&self.objects).args(flags).arg(subcommand).args(args).arg(&self.runtime).arg(self.path(prefix)).arg(source);
        run(&mut command, self.temp.path(), Duration::from_secs(180))
    }
    pub fn raw(&self, flags: &[&str]) -> Run { let mut cmd = Command::new(&self.compiler); cmd.arg("--interfaces").arg(&self.interfaces).arg("--objects").arg(&self.objects).args(flags); run(&mut cmd, self.temp.path(), Duration::from_secs(180)) }
    #[allow(dead_code)]
    pub fn effect_test(&self) -> String { fs::read_to_string(self.root.join("seed/prelude/effect/test.cinch")).or_else(|_| fs::read_to_string(self.root.join("compiler/prelude/effect/test.cinch"))).unwrap() }
    #[allow(dead_code)]
    pub fn effect_benchmark(&self) -> String { fs::read_to_string(cinch_bootstrap::bootstrap::seed_source_root(&self.root).join("prelude/effect/benchmark.cinch")).unwrap() }
    pub fn report(&self, name: &str) -> Json { json::parse(&fs::read_to_string(self.path(name)).unwrap()).unwrap() }
    pub fn diagnostics(&self, prefix: &str, output: &Run) -> String { fs::read_to_string(self.path(&format!("{prefix}.ll.diagnostics"))).unwrap_or_else(|_| format!("{}{}", output.stdout, output.stderr)) }
}
pub fn clang() -> String { env::var("CINCH_CLANG").unwrap_or_else(|_| sys::which("clang-19").or_else(|| sys::which("clang")).expect("clang required").to_string_lossy().into_owned()) }
pub fn rows<'a>(json: &'a Json, key: &str) -> &'a [Json] { json.get(key).unwrap().as_array().unwrap() }
#[allow(dead_code)]
pub fn number(value: &Json) -> f64 { match value { Json::Int(n) => *n as f64, Json::Float(n) => *n, _ => panic!("not numeric: {value:?}") } }
pub fn field<'a>(json: &'a Json, name: &str) -> &'a Json { json.get(name).unwrap() }
