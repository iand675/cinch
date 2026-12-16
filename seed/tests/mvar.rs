//! Native MVar end-to-end tests, including reference-count debugging.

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
    let dir = std::env::temp_dir().join(format!("cinch_mvar_{tag}_{}_{n}", std::process::id()));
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

fn run(exe: &Path, debug: bool, threads: usize) -> Output {
    let mut cmd = Command::new(exe);
    cmd.env("CINCH_HEAP_LIMIT", "512M")
        .env("CINCH_LEAK_CHECK", "1")
        .env_remove("CINCH_ALLOC_STATS");
    cmd.env("CINCH_THREADS", threads.to_string());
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
            child.kill().expect("kill hung MVar program");
            panic!("MVar program timed out: {:?}", child.wait_with_output());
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

/// Build `src` both ways and run each build `runs` times: every run
/// exits 0 with nothing leaked. A program reports which of its checks
/// failed through its exit code.
fn expect_clean(tag: &str, src: &str, runs: usize) {
    let dir = project(tag, src);
    for debug in [false, true] {
        let exe = build(&dir, debug);
        for threads in [1, 4] {
            for i in 0..runs {
                let out = run(&exe, debug, threads);
                assert_eq!(
                    out.status.code(),
                    Some(0),
                    "{tag} (debug {debug}, threads {threads}, run {i}): {out:?}"
                );
                assert_eq!(
                    leaked(&out),
                    0,
                    "{tag} (debug {debug}, threads {threads}, run {i}): {out:?}"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `src` is refused by the checker with a message containing `needle`.
fn expect_refused(tag: &str, src: &str, needle: &str) {
    let dir = project(tag, src);
    match common::check(&dir, "Main.cinch") {
        Ok(()) => panic!("{tag}: accepted, expected a refusal containing {needle:?}"),
        Err(e) => assert!(
            e.contains(needle),
            "{tag}: refused with {e:?}, expected {needle:?}"
        ),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mvar_full_empty_read_swap_and_nonblocking_operations() {
    expect_clean(
        "mvar_basic",
        common::cinch_corpus::source("mvar", "mvar_full_empty_read_swap_and_nonblocking_operations"),
        1,
    );
}

/// Two-way backpressure on actual scheduler fibers, carrying freshly
/// allocated lists. Also checks publication and ownership of each value.
#[test]
fn mvar_concurrent_handoff_delivers_counted_values_once() {
    expect_clean(
        "mvar_handoff",
        common::cinch_corpus::source("mvar", "mvar_concurrent_handoff_delivers_counted_values_once"),
        3,
    );
}

#[test]
fn mvar_cancelled_calls_unregister_from_all_wait_queues() {
    expect_clean(
        "mvar_cancel",
        common::cinch_corpus::source("mvar", "mvar_cancelled_calls_unregister_from_all_wait_queues"),
        3,
    );
}

#[test]
fn an_mvar_of_an_unshareable_value_cannot_cross_into_two_tasks() {
    expect_refused(
        "mvar_unshareable",
        common::cinch_corpus::source("mvar", "an_mvar_of_an_unshareable_value_cannot_cross_into_two_tasks"),
        "shareable evidence",
    );
}

#[test]
fn mvar_preserves_raw_wide_and_counted_representations() {
    expect_clean(
        "representations",
        common::cinch_corpus::source("mvar", "mvar_preserves_raw_wide_and_counted_representations"),
        1,
    );
}

#[test]
fn mvar_immediately_available_cancellable_calls_succeed() {
    expect_clean(
        "cancel_success",
        common::cinch_corpus::source("mvar", "mvar_immediately_available_cancellable_calls_succeed"),
        1,
    );
}

#[test]
fn mvar_access_cannot_be_hidden_in_a_pure_function() {
    expect_refused(
        "pure",
        common::cinch_corpus::source("mvar", "mvar_access_cannot_be_hidden_in_a_pure_function"),
        common::cinch_corpus::source("mvar", "mvar_access_cannot_be_hidden_in_a_pure_function_2"),
    );
}

#[test]
fn mvar_intrinsics_cannot_be_redeclared_as_pure() {
    expect_refused(
        "pure_intrinsic",
        common::cinch_corpus::source("mvar", "mvar_intrinsics_cannot_be_redeclared_as_pure"),
        "intrinsic cinch.runtime.mvarNew has type",
    );
}

#[test]
fn mvar_cancellation_racing_handoff_never_loses_or_duplicates_a_value() {
    expect_clean(
        "cancel_race",
        common::cinch_corpus::source("mvar", "mvar_cancellation_racing_handoff_never_loses_or_duplicates_a_value"),
        3,
    );
}
