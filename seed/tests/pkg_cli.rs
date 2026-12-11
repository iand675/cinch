//! The `cinch/cli` package (`packages/cli`): its own suites (options read
//! from words, routing and help, commands gathered into `cli-app`) built
//! leak-checked, and a consumer package that vendors it, with handlers in
//! modules its `main` does not import.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn package_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages/cli")
}

fn base_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude")
}

fn fresh_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cinch_pkg_cli_{tag}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp project");
    dir
}

/// Copy the package's manifest and the directories `dirs` (sources, not
/// build outputs) into `dst`.
fn copy_package(dst: &Path, dirs: &[&str]) {
    let src = package_dir();
    std::fs::create_dir_all(dst).expect("create package copy");
    std::fs::copy(src.join("package.toml"), dst.join("package.toml")).expect("copy package.toml");
    let mut pending: Vec<PathBuf> = dirs.iter().map(PathBuf::from).collect();
    while let Some(rel) = pending.pop() {
        let from = src.join(&rel);
        if from.is_dir() {
            std::fs::create_dir_all(dst.join(&rel)).expect("create package subdirectory");
            for entry in std::fs::read_dir(&from).expect("read package directory") {
                pending.push(rel.join(entry.expect("package directory entry").file_name()));
            }
        } else if from.is_file() && from.extension().is_some_and(|e| e == "cinch") {
            std::fs::copy(&from, dst.join(&rel)).expect("copy package file");
        }
    }
}

fn run_with_timeout(exe: &Path, cwd: &Path, args: &[&str]) -> Output {
    let mut child = Command::new(exe)
        .args(args)
        .current_dir(cwd)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "1G")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn program");
    let start = Instant::now();
    while child.try_wait().expect("poll program").is_none() {
        if start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            panic!("program timed out: {:?}", child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().expect("collect program output")
}

fn leaked_blocks(out: &Output) -> u64 {
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err
        .lines()
        .find(|l| l.starts_with("cinch-leak:"))
        .unwrap_or_else(|| panic!("no cinch-leak line in stderr: {err}"));
    line.split_whitespace()
        .find_map(|w| w.strip_prefix("leaked="))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no leaked= field in {line}"))
}

fn build(dir: &Path, entry: &str, exe: &Path) {
    std::env::set_var("CINCH_BASE", base_dir());
    let profile = TargetProfile { reclaim: true, ..TargetProfile::native() };
    common::drive_with_profile(Mode::Build, StageMode::Refresh, dir, entry, Some(exe.to_path_buf()), &profile)
        .unwrap_or_else(|e| panic!("{entry}: build failed: {e}"));
}

/// Build `tests/<suite>.cinch` from a package copy and require exit 0 (no
/// failed check) with no leaked blocks.
fn run_suite(suite: &str) {
    let dir = fresh_dir(suite);
    copy_package(&dir, &["src", "tests"]);
    let exe = dir.join(suite);
    build(&dir, &format!("tests/{suite}.cinch"), &exe);
    let out = run_with_timeout(&exe, &dir, &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{suite}: failed checks\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert_eq!(leaked_blocks(&out), 0, "{suite}: leaked blocks");
    common::cleanup(&dir);
}

#[test]
fn options_are_read_from_words_and_routed() {
    run_suite("options_test");
}

#[test]
fn gathered_commands_dispatch_through_cli_app() {
    run_suite("app_test");
}

const CONSUMER_MANIFEST: &str = r#"schema = 2
name = "acme/calc"
version = "0.1.0"

modules = [
  { name = "main", path = "main.cinch" },
  { name = "commands", path = "commands.cinch" },
  { name = "commands/math", path = "commands/math.cinch" },
  { name = "commands/db", path = "commands/db.cinch" },
]
"#;

const GRANT: &str = r#"
[[meta_plugins]]
module = "cli/meta"
allow = ["decls", "diagnostics"]
"#;

const MATH: &str = r#"import cli
import algebra/semigroup ((<>))
import data/string (string-to-bytes)

export Operands, add

data Operands deriving (CliOptions) = {
  #[positional]
  #[help("The first number")]
  a: Int,
  #[positional]
  #[help("The second number")]
  b: Int,
}

#[command("add", "Add two numbers")]
add: Operands -> [IO r] Int
add x = do
  _ <- ioWrite (string-to-bytes (int-to-string (x.a + x.b) <> "\n"))
  0
"#;

const DB: &str = r#"import cli
import data/string (string-to-bytes)

export Migrate, migrate

data Migrate deriving (CliOptions) = {
  #[short("n")]
  #[help("Print the plan only")]
  dry-run: Bool,
}

#[command("db migrate", "Apply pending migrations")]
migrate: Migrate -> [IO r] Int
migrate m = do
  _ <- ioWrite (string-to-bytes (if m.dry-run then "would migrate\n" else "migrated\n"))
  0
"#;

/// `main` imports `commands`, which imports the two handler modules; `main`
/// itself imports neither.
const COMMANDS: &str = "import commands/math\nimport commands/db\n\nexport ready\n\nready: Bool\nready = True\n";

const MAIN: &str = r#"import cli
import commands

#[cli-app("calc", "A calculator")]
main: [IO r] Int
main = main-with cli-app
"#;

/// A consumer project: its own package with `cinch/cli` vendored, the
/// manifest `manifest`, and the handler modules `math` and `db`.
fn consumer(tag: &str, manifest: &str, math: &str, db: &str) -> PathBuf {
    let dir = fresh_dir(tag);
    copy_package(&dir.join("vendor/cli"), &["src"]);
    std::fs::create_dir_all(dir.join("commands")).unwrap();
    std::fs::write(dir.join("package.toml"), manifest).unwrap();
    std::fs::write(dir.join("main.cinch"), MAIN).unwrap();
    std::fs::write(dir.join("commands.cinch"), COMMANDS).unwrap();
    std::fs::write(dir.join("commands/math.cinch"), math).unwrap();
    std::fs::write(dir.join("commands/db.cinch"), db).unwrap();
    dir
}

/// The check error of a consumer project.
fn consumer_error(tag: &str, manifest: &str, math: &str, db: &str) -> String {
    std::env::set_var("CINCH_BASE", base_dir());
    let dir = consumer(tag, manifest, math, db);
    let res = common::drive_with_profile(Mode::Check, StageMode::Refresh, &dir, "main.cinch", None, &TargetProfile::native());
    common::cleanup(&dir);
    res.expect_err(&format!("{tag}: the consumer must be refused"))
}

#[test]
fn a_consumer_package_dispatches_handlers_main_does_not_import() {
    let dir = consumer("consumer", &format!("{CONSUMER_MANIFEST}{GRANT}"), MATH, DB);
    let exe = dir.join("calc");
    build(&dir, "main.cinch", &exe);
    let run = |args: &[&str]| {
        let out = run_with_timeout(&exe, &dir, args);
        assert_eq!(leaked_blocks(&out), 0, "{args:?}: leaked blocks");
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned())
    };
    assert_eq!(run(&["add", "2", "3"]), (Some(0), "5\n".to_string()));
    assert_eq!(run(&["add", "--", "-2", "5"]), (Some(0), "3\n".to_string()));
    assert_eq!(run(&["db", "migrate", "-n"]), (Some(0), "would migrate\n".to_string()));
    let (code, help) = run(&["--help"]);
    assert_eq!(code, Some(0));
    assert!(
        help.contains("  add         Add two numbers\n  db migrate  Apply pending migrations\n"),
        "every command of the package, in name order:\n{help}"
    );
    let (code, group) = run(&["db"]);
    assert_eq!(code, Some(2), "a group alone is not a command");
    assert!(group.contains("Usage: calc db <command> [options]"), "{group}");
    let (code, err) = run(&["add", "two", "3"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("invalid value 'two' for <a>: expected an integer"), "{err}");
    common::cleanup(&dir);
}

#[test]
fn a_consumer_without_the_meta_plugin_grant_is_refused() {
    let err = consumer_error("no_grant", CONSUMER_MANIFEST, MATH, DB);
    assert!(err.contains("E-META-CAPABILITY") && err.contains("cli/meta"), "{err}");
}

#[test]
fn a_handler_its_module_does_not_export_is_refused() {
    let math = MATH.replace("export Operands, add", "export Operands");
    let err = consumer_error("private", &format!("{CONSUMER_MANIFEST}{GRANT}"), &math, DB);
    assert!(
        err.contains("'commands/math/add") && err.contains("not exported from `commands/math`"),
        "{err}"
    );
}

#[test]
fn two_handlers_with_one_name_are_an_error() {
    let db = DB.replace("#[command(\"db migrate\",", "#[command(\"add\",");
    let err = consumer_error("duplicate", &format!("{CONSUMER_MANIFEST}{GRANT}"), MATH, &db);
    assert!(err.contains("E-CLI-DUPLICATE-COMMAND") && err.contains("command 'add'"), "{err}");
}
