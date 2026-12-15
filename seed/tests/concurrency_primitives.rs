//! End-to-end tests for Increment 1 concurrency primitives and zero-contention
//! parallelism:
//! - `Effect.Concurrent.Atomic` (`AtomicI64`, `AtomicU64`, `AtomicBool`, `atomic-fence`)
//! - `Effect.Concurrent.RwLock` (concurrent readers + writer swaps over counted values)
//! - `Ref r a` region-scoped shared borrow capture into `parMap`
//! - `parMap` inside `cinch.runtime.arenaEnterPhase` / `cinch.runtime.arenaExitPhase`

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;

mod common;
use common::drive_with_profile;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn project(tag: &str, src: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cinch_conc_{tag}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");
    std::fs::write(dir.join("Main.cinch"), src).expect("write source");
    dir
}

fn build(dir: &Path, debug: bool) -> PathBuf {
    let exe = dir.join(if debug { "prog_dbg" } else { "prog" });
    let profile = TargetProfile {
        reclaim: true,
        rc_debug: debug,
        ..TargetProfile::native()
    };
    drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        dir,
        "Main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .unwrap_or_else(|e| panic!("build failed: {e}"));
    exe
}

fn run(exe: &Path, debug: bool, threads: usize, stats: bool) -> Output {
    let mut cmd = Command::new(exe);
    cmd.env("CINCH_HEAP_LIMIT", "512M")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_THREADS", threads.to_string());
    if stats {
        cmd.env("CINCH_ALLOC_STATS", "1");
    } else {
        cmd.env_remove("CINCH_ALLOC_STATS");
    }
    if debug {
        cmd.env("CINCH_RC_DEBUG", "1");
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn program");
    let start = Instant::now();
    while child.try_wait().expect("poll program").is_none() {
        if start.elapsed() > Duration::from_secs(30) {
            child.kill().expect("kill hung test program");
            panic!("test program timed out: {:?}", child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().expect("program output")
}

fn leaked(out: &Output) -> u64 {
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err
        .lines()
        .find(|l| l.starts_with("cinch-leak:"))
        .unwrap_or_else(|| panic!("no leak line: {err}"));
    line.split_whitespace()
        .find_map(|w| w.strip_prefix("leaked="))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no leaked= in {line}"))
}

fn expect_clean(tag: &str, src: &str, runs: usize) {
    let dir = project(tag, src);
    for debug in [false, true] {
        let exe = build(&dir, debug);
        for _ in 0..runs {
            let out = run(&exe, debug, 4, false);
            assert!(
                out.status.success(),
                "{tag} (debug={debug}) failed with {:?}\nstdout: {}\nstderr: {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr),
            );
            assert_eq!(
                leaked(&out),
                0,
                "{tag} (debug={debug}) leaked blocks: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn atomic_multithreaded_fetch_add_cas_and_bool() {
    expect_clean(
        "atomic_mt",
        common::cinch_corpus::source("concurrency_primitives", "atomic_multithreaded_fetch_add_cas_and_bool"),
        2,
    );
}

#[test]
fn rwlock_concurrent_readers_and_writer_swaps_counted_values() {
    expect_clean(
        "rwlock_mt",
        common::cinch_corpus::source("concurrency_primitives", "rwlock_concurrent_readers_and_writer_swaps_counted_values"),
        2,
    );
}

#[test]
fn par_map_captures_region_ref_borrow_without_leaks() {
    expect_clean(
        "par_map_ref",
        common::cinch_corpus::source("concurrency_primitives", "par_map_captures_region_ref_borrow_without_leaks"),
        2,
    );
}

#[test]
fn phase_arena_with_par_map_and_heap_leaves_is_zero_leak_and_immortal() {
    let src = common::cinch_corpus::source("concurrency_primitives", "phase_arena_with_par_map_and_heap_leaves_is_zero_leak_and_immortal");
    let dir = project("phase_arena_par", src);
    for debug in [false, true] {
        let exe = build(&dir, debug);
        let out = run(&exe, debug, 4, true);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "phase_arena_par (debug={debug}) failed with {:?}\nstderr: {stderr}",
            out.status.code()
        );
        assert_eq!(leaked(&out), 0, "phase_arena_par leaked: {stderr}");
        // Verify arena actually served immortal blocks.
        let arena_line = stderr
            .lines()
            .find(|l| l.contains("arena-blocks="))
            .unwrap_or_else(|| panic!("expected arena-blocks in stderr: {stderr}"));
        let arena_blocks: u64 = arena_line
            .split_whitespace()
            .find_map(|w| w.strip_prefix("arena-blocks="))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        assert!(
            arena_blocks > 0,
            "expected phase arena to serve >0 blocks, got: {arena_line}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
