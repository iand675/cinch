//! End-to-end tests for Phase C1 pure-Cinch concurrent stdlib modules:
//!   - `Algebra.Semilattice` (`Semilattice`, `is-at-least`, `All`, `Any`)
//!   - `Data.Concurrent.OnceCell.Kernel` (`by bv_decide` proofs + negative mutation test)
//!   - `Data.Concurrent.OnceCell` (4-fiber single-compute deduplication)
//!   - `Data.Concurrent.HashMap` (4-fiber concurrent insert/lookup/delete/size)
//!   - `Data.Concurrent.Interner` (4-fiber concurrent interning & bijective resolve)
//!   - `Effect.Stm.TMap` (atomic multi-key transfer + `tmap-await-key` retry wakeup)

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
    let dir = std::env::temp_dir().join(format!(
        "cinch_concurrent_stdlib_{tag}_{}_{n}",
        std::process::id()
    ));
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
        .env_remove("CINCH_ALLOC_STATS")
        .env("CINCH_THREADS", threads.to_string());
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
            child.kill().expect("kill hung program");
            panic!("program timed out: {:?}", child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().expect("program output")
}

fn check_ok(tag: &str, src: &str, threads: usize) {
    let dir = project(tag, src);
    let exe = build(&dir, true);
    let out = run(&exe, true, threads);
    assert!(
        out.status.success(),
        "{tag} failed (status {:?}):\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn semilattice_laws_and_is_at_least_work_for_all_and_any() {
    check_ok(
        "semilattice",
        common::cinch_corpus::source("concurrent_stdlib", "semilattice_laws_and_is_at_least_work_for_all_and_any"),
        1,
    );
}

#[test]
fn once_cell_kernel_negative_mutation_fails_bv_decide() {
    // Mutate `once-kernel-step` so `once-ready` regresses to `once-empty` on claim.
    // The `by bv_decide` proof must refuse compilation immediately.
    let src = common::cinch_corpus::source("concurrent_stdlib", "once_cell_kernel_negative_mutation_fails_bv_decide");
    let dir = project("once_kernel_neg", src);
    let profile = TargetProfile::native();
    let res = drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &profile,
    );
    assert!(
        res.is_err(),
        "mutated OnceCell kernel guard must fail by bv_decide compilation"
    );
}

#[test]
fn once_cell_deduplicates_concurrent_initializers_across_four_fibers() {
    check_ok(
        "once_cell_concurrent",
        common::cinch_corpus::source("concurrent_stdlib", "once_cell_deduplicates_concurrent_initializers_across_four_fibers"),
        4,
    );
}

#[test]
fn concurrent_hashmap_handles_four_fiber_disjoint_inserts_and_deletes() {
    check_ok(
        "concurrent_hashmap",
        common::cinch_corpus::source("concurrent_stdlib", "concurrent_hashmap_handles_four_fiber_disjoint_inserts_and_deletes"),
        4,
    );
}

#[test]
fn concurrent_interner_converges_on_canonical_ids_across_four_fibers() {
    check_ok(
        "concurrent_interner",
        common::cinch_corpus::source("concurrent_stdlib", "concurrent_interner_converges_on_canonical_ids_across_four_fibers"),
        4,
    );
}

#[test]
fn stm_tmap_supports_atomic_transfers_and_retry_await_key() {
    check_ok(
        "stm_tmap",
        common::cinch_corpus::source("concurrent_stdlib", "stm_tmap_supports_atomic_transfers_and_retry_await_key"),
        4,
    );
}

#[test]
fn concurrent_lru_evicts_least_recently_used_entry() {
    check_ok(
        "concurrent_lru",
        common::cinch_corpus::source("concurrent_stdlib", "concurrent_lru_evicts_least_recently_used_entry"),
        4,
    );
}

#[test]
fn par_map_scope_supports_stm_and_preserves_order() {
    check_ok(
        "par_map_scope_stm",
        common::cinch_corpus::source("concurrent_stdlib", "par_map_scope_supports_stm_and_preserves_order"),
        4,
    );
}

#[test]
fn unified_atomic_data_family_supports_i64_u64_bool_and_update() {
    check_ok(
        "unified_atomic_family",
        common::cinch_corpus::source("concurrent_stdlib", "unified_atomic_data_family_supports_i64_u64_bool_and_update"),
        4,
    );
}

#[test]
fn det_lvar_stdlib_and_conflict_refusals_work_across_worker_counts() {
    let src = common::cinch_corpus::source("concurrent_stdlib", "det_lvar_stdlib_and_conflict_refusals_work_across_worker_counts");
    // Confluence check: identical result with 1 worker and 4 workers.
    check_ok("det_lvar_1", src, 1);
    check_ok("det_lvar_4", src, 4);
}

