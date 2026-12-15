//! Reclamation across tasks (design/reclamation.md section 8, slice S9):
//! a spawn marks everything its body reaches as atomically counted, the
//! task's result moves to its join, and whichever thread drops a shared
//! block last frees it. Each program is built with reference counting
//! (`TargetProfile::reclaim`) and runs under `CINCH_LEAK_CHECK=1`, plainly
//! and from a `rc_debug` build under `CINCH_RC_DEBUG=1`, where a count
//! operation on a freed block traps (exit 71) instead of reading reused
//! memory.
//!
//! The sizes are chosen so that a missing atomic fails every run, not by
//! luck: the shared-list program has five threads (the parent and four
//! tasks) traversing the same 1000-cell list 150 times each at once, so
//! about 1.5 million dup and drop pairs land on 1000 shared headers that
//! fit in cache together. With marking switched off in a copy of the
//! runtime (the counts left plain and racing), it faulted in 10 of 10 runs,
//! and so did the shared-tree program in 6 of 6; with marking, both pass
//! every run.

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;

mod common;
use common::drive_with_profile;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

fn project(tag: &str, src: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cinch_rct_{tag}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");
    std::fs::write(dir.join("Main.cinch"), src).expect("write source");
    dir
}

fn build(dir: &Path, debug: bool) -> PathBuf {
    let exe = dir.join(if debug { "prog_dbg" } else { "prog" });
    let profile = TargetProfile { reclaim: true, rc_debug: debug, ..TargetProfile::native() };
    drive_with_profile(Mode::Build, StageMode::Refresh, dir, "Main.cinch", Some(exe.clone()), &profile)
        .unwrap_or_else(|e| panic!("build failed: {e}"));
    exe
}

fn run(exe: &Path, debug: bool) -> Output {
    let mut cmd = Command::new(exe);
    cmd.env("CINCH_HEAP_LIMIT", "512M").env("CINCH_LEAK_CHECK", "1").env_remove("CINCH_ALLOC_STATS");
    if debug {
        cmd.env("CINCH_RC_DEBUG", "1");
    }
    cmd.output().expect("spawn program")
}

fn leaked(out: &Output) -> u64 {
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().find(|l| l.starts_with("cinch-leak:")).unwrap_or_else(|| panic!("no leak line: {err}"));
    line.split_whitespace()
        .find_map(|w| w.strip_prefix("leaked="))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no leaked= in {line}"))
}

/// Build `src` both ways and run each build `runs` times: every run
/// exits 0 with nothing leaked.
fn expect_clean(tag: &str, src: &str, runs: usize) {
    let dir = project(tag, src);
    for debug in [false, true] {
        let exe = build(&dir, debug);
        for i in 0..runs {
            let out = run(&exe, debug);
            assert_eq!(out.status.code(), Some(0), "{tag} (debug {debug}, run {i}): {out:?}");
            assert_eq!(leaked(&out), 0, "{tag} (debug {debug}, run {i}): {out:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The parent and four tasks read one list at the same time, then drop
/// it: the list's cells are counted from five threads at once.
fn shared_list_src() -> &'static str {
    common::cinch_corpus::source("reclamation_tasks", "shared_list")
}

#[test]
fn tasks_share_a_list_with_their_parent_and_drop_it() {
    expect_clean("shared_list", shared_list_src(), 20);
}

/// Task results cross back to the parent: one task's join is its own
/// `Ok` block; two tasks' join is a tuple whose map follows the payloads
/// (a list, counted, beside a raw `Bool`); a failed join keeps the `Err`
/// and drops the other member's list.
fn joined_results_src() -> &'static str {
    common::cinch_corpus::source("reclamation_tasks", "joined_results")
}

#[test]
fn a_child_returns_fresh_structures_through_join() {
    expect_clean("joined", joined_results_src(), 3);
}

/// The parent's only reference to each tree moves into four tasks that
/// finish at different times: the last of them frees it, on its own
/// thread.
fn last_drops_src() -> &'static str {
    common::cinch_corpus::source("reclamation_tasks", "last_drops")
}

#[test]
fn the_last_task_to_finish_frees_a_shared_tree() {
    expect_clean("last_drops", last_drops_src(), 5);
}
