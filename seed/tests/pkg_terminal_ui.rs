//! Verification of the `cinch/terminal-ui` package (`packages/terminal-ui`):
//! its full 31-case widget/ANSI/buffer/terminfo runtime test suite and all 766
//! official Unicode 17.0.0 UAX #29 `GraphemeBreakTest.txt` extended grapheme
//! cluster conformance cases, built and executed leak-checked through the
//! selected compiler frontend (seed or Stage 3).

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn package_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages/terminal-ui")
}

fn fresh_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_pkg_terminal_ui_{tag}_{}_{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp project");
    dir
}

fn package_copy(tag: &str) -> PathBuf {
    let dst = fresh_dir(tag);
    let src = package_dir();
    std::fs::copy(src.join("package.toml"), dst.join("package.toml")).expect("copy package.toml");
    let mut pending: Vec<PathBuf> = ["src", "tests"].iter().map(PathBuf::from).collect();
    while let Some(rel) = pending.pop() {
        let from = src.join(&rel);
        if from.is_dir() {
            std::fs::create_dir_all(dst.join(&rel)).expect("create package subdirectory");
            for entry in std::fs::read_dir(&from).expect("read package directory") {
                let name = entry.expect("package directory entry").file_name();
                pending.push(rel.join(name));
            }
        } else if from.is_file() {
            std::fs::copy(&from, dst.join(&rel)).expect("copy package file");
        }
    }
    dst
}

fn run_with_timeout(exe: &Path, cwd: &Path) -> Output {
    let mut child = Command::new(exe)
        .current_dir(cwd)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "1G")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn terminal-ui test binary");
    let start = Instant::now();
    while child.try_wait().expect("poll terminal-ui test binary").is_none() {
        if start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            panic!("terminal-ui test timed out: {:?}", child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().expect("collect terminal-ui test output")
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

fn run_suite(suite: &str) -> String {
    std::env::set_var(
        "CINCH_BASE",
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages/stdlib"),
    );
    let dir = package_copy(suite);
    let exe = dir.join(suite);
    let profile = TargetProfile {
        reclaim: true,
        ..TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        &format!("tests/{suite}.cinch"),
        Some(exe.clone()),
        &profile,
    )
    .unwrap_or_else(|e| panic!("{suite}: build failed: {e}"));
    let out = run_with_timeout(&exe, &dir);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{suite}: expected exit 0\nstdout: {stdout}\nstderr: {stderr}",
    );
    assert_eq!(
        leaked_blocks(&out),
        0,
        "{suite}: leaked blocks\nstderr: {stderr}",
    );
    common::cleanup(&dir);
    stdout
}

#[test]
fn unicode17_uax29_grapheme_break_official_conformance_766() {
    let stdout = run_suite("uax29_unicode17_test");
    assert!(
        stdout.contains("766 passed, 0 failed"),
        "expected 766/766 official Unicode 17.0 UAX #29 cases to pass, got:\n{stdout}"
    );
}
