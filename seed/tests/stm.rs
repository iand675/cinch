//! `Effect.Stm` end to end: what a transaction guarantees, observed from
//! programs.
//!
//! Each test compiles a real project that imports the modules under test
//! (`Effect.Stm` and the structures under it) from the base package, as
//! a consumer does. Every program is built with reference counting
//! twice, plainly and as an `rc_debug` build, and runs under
//! `CINCH_LEAK_CHECK=1`; the debug build also runs under
//! `CINCH_RC_DEBUG=1`, where a count operation on a freed block traps and
//! a freed cell reads as poison. A transaction replaces counted values
//! under concurrent readers, so "exits 0 with nothing leaked, in both
//! builds" is the claim that the cell's two rules hold
//! (`seed/runtime/src/stm.rs`), not a formality.
//!
//! The concurrent programs are sized so that the bug each one names shows
//! on every run when it is present, and they run several times because a
//! race that needs an unlucky schedule is still a race.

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
    let dir = std::env::temp_dir().join(format!("cinch_stm_{tag}_{}_{n}", std::process::id()));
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
/// exits 0 with nothing leaked. A program reports which of its checks
/// failed through its exit code.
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

/// `src` is refused by the checker with a message containing `needle`.
fn expect_refused(tag: &str, src: &str, needle: &str) {
    let dir = project(tag, src);
    match common::check(&dir, "Main.cinch") {
        Ok(()) => panic!("{tag}: accepted, expected a refusal containing {needle:?}"),
        Err(e) => assert!(e.contains(needle), "{tag}: refused with {e:?}, expected {needle:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// One transaction's reads see its own earlier writes, and what it wrote
/// is there afterwards: the exit code names the first step that was
/// wrong.
#[test]
fn a_transaction_reads_its_own_writes_and_commits_them() {
    expect_clean(
        "own_writes",
        common::cinch_corpus::source("stm", "a_transaction_reads_its_own_writes_and_commits_them"),
        1,
    );
}

/// `or-else` runs its second transaction only when the first would wait,
/// and nothing the first wrote survives; `retry` inside it does not block.
/// `tvar-state` threads a result out of the transition. `Data.Option`
/// exports an `or-else` of its own, so a module that wants both imports
/// one of them `hiding` it.
#[test]
fn or_else_discards_the_branch_that_would_wait() {
    expect_clean(
        "or_else",
        common::cinch_corpus::source("stm", "or_else_discards_the_branch_that_would_wait"),
        1,
    );
}

/// Four tasks add to one variable 20000 times each. A lost update (two
/// commits reading the same value) leaves the total short.
#[test]
fn concurrent_increments_are_not_lost() {
    expect_clean(
        "increments",
        common::cinch_corpus::source("stm", "concurrent_increments_are_not_lost"),
        3,
    );
}

/// Three tasks move units between eight accounts while a fourth sums all
/// eight in one transaction, 20000 times. Every sum is the constant total:
/// a transaction that could observe one account after a transfer and
/// another before it would see a different one.
#[test]
fn a_transaction_sees_one_snapshot_of_many_variables() {
    expect_clean(
        "snapshot",
        common::cinch_corpus::source("stm", "a_transaction_sees_one_snapshot_of_many_variables"),
        3,
    );
}

/// A consumer waits in `retry` for a one-place slot to fill and a producer
/// waits for it to empty, 5000 times each way. A wake lost once would
/// leave both asleep and the test hung; an element delivered twice or
/// dropped changes the sum.
#[test]
fn retry_waits_until_a_commit_changes_what_it_read() {
    expect_clean(
        "handoff",
        common::cinch_corpus::source("stm", "retry_waits_until_a_commit_changes_what_it_read"),
        3,
    );
}

/// A task waiting in `retry` for a variable nobody writes is asked to
/// cancel when its sibling fails. `atomically-or-cancel` returns `None`,
/// the task records that it did, and the join returns the sibling's
/// failure. Without the cancellation wake the join would never return.
#[test]
fn a_cancelled_task_stops_waiting_in_retry() {
    expect_clean(
        "cancel",
        common::cinch_corpus::source("stm", "a_cancelled_task_stops_waiting_in_retry"),
        3,
    );
}

/// A task waits in `atomically-or-cancel` for a value its sibling never
/// writes, while the sibling commits to the same variable in a loop, so
/// the waiter's attempts keep running again. A third task fails once the
/// writer has committed 100 times (it waits for that in a transaction, not
/// a sleep), which cancels the scope. The waiter must return `None` on a
/// retry, record that it did, and let the join return the failure; a
/// retry path without a cancellation check would keep it running.
#[test]
fn a_cancelled_task_stops_retrying_a_contended_transaction() {
    expect_clean(
        "cancel_contended",
        common::cinch_corpus::source("stm", "a_cancelled_task_stops_retrying_a_contended_transaction"),
        3,
    );
}

/// Two tasks keep replacing a list in a shared variable while two others
/// read it and sum it, 20000 times each. Every list sums to 100, so a
/// reader that got a list a writer had already released (a count taken
/// outside the pin), or a list that was never marked shared, fails the
/// sum, the leak check, or the debug build's freed-block trap.
#[test]
fn replaced_values_stay_alive_for_the_readers_that_hold_them() {
    expect_clean(
        "replace",
        common::cinch_corpus::source("stm", "replaced_values_stay_alive_for_the_readers_that_hold_them"),
        3,
    );
}

/// One transaction creates a variable, stores it in a shared variable and
/// writes to the new variable as well. The second write's value must be
/// marked shared although its variable was private when the commit began;
/// another task then reads through the shared variable while the first
/// keeps replacing the inner value.
#[test]
fn a_variable_published_and_written_in_one_transaction_is_shared_whole() {
    expect_clean(
        "publish",
        common::cinch_corpus::source("stm", "a_variable_published_and_written_in_one_transaction_is_shared_whole"),
        3,
    );
}

/// The publish walk marks one level of a created-and-stored chain per
/// sweep, so a three-deep chain needs three marking passes plus the
/// settling pass: the `n + 1` bound `publish-all` is written with. A
/// commit that stopped a pass early would install a value that was still
/// private (or release one still reachable), which the readers, the leak
/// check and the debug build's freed-block trap would all catch.
#[test]
fn a_three_deep_created_chain_is_published_whole() {
    expect_clean(
        "publish_chain",
        common::cinch_corpus::source("stm", "a_three_deep_created_chain_is_published_whole"),
        3,
    );
}

/// A bounded queue of capacity 4 between one producer and two consumers:
/// every element arrives exactly once (the sum), in order per consumer is
/// not claimed, and the producer never finds more than the capacity
/// queued (a write that got past the bound would show in `peak`).
#[test]
fn a_bounded_queue_delivers_each_element_once_within_its_capacity() {
    expect_clean(
        "tbqueue",
        common::cinch_corpus::source("stm", "a_bounded_queue_delivers_each_element_once_within_its_capacity"),
        3,
    );
}

/// The unbounded queue keeps arrival order across the point where the
/// front list runs dry and the back list is reversed into it, `unget`
/// puts an element back at the front, and `flush` answers the rest in
/// order.
#[test]
fn a_queue_is_first_in_first_out_across_its_two_lists() {
    expect_clean(
        "tqueue",
        common::cinch_corpus::source("stm", "a_queue_is_first_in_first_out_across_its_two_lists"),
        1,
    );
}

/// `tqueue-new-io` answers a fresh, empty queue. It is a nullary
/// `[STM] TQueue a` value, so every use of it runs the computation
/// again and allocates new cells: a program that needs one queue must
/// bind it once (or build it in a transaction, as the FIFO test does).
/// This test uses it exactly once, which is what the type supports.
#[test]
fn tqueue_new_io_answers_one_fresh_empty_queue_per_use() {
    expect_clean(
        "tqueue_new_io",
        common::cinch_corpus::source("stm", "tqueue_new_io_answers_one_fresh_empty_queue_per_use"),
        1,
    );
}

/// A semaphore of two permits around a section four tasks enter 2000
/// times each: the number inside never exceeds two, and every permit is
/// back at the end.
#[test]
fn a_semaphore_admits_no_more_than_its_permits() {
    expect_clean(
        "tsem",
        common::cinch_corpus::source("stm", "a_semaphore_admits_no_more_than_its_permits"),
        3,
    );
}

/// A transaction is built from pure functions: a continuation that writes
/// to stdout has an effect row, and `stm-bind` takes none.
#[test]
fn io_inside_a_transaction_is_refused() {
    expect_refused(
        "io",
        common::cinch_corpus::source("stm", "io_inside_a_transaction_is_refused"),
        common::cinch_corpus::source("stm", "io_inside_a_transaction_is_refused_2"),
    );
}

/// A `do` block's continuations run once per attempt, so a value that
/// must be used exactly once cannot be captured by one.
#[test]
fn a_linear_value_cannot_cross_a_transaction_step() {
    expect_refused(
        "linear",
        common::cinch_corpus::source("stm", "a_linear_value_cannot_cross_a_transaction_step"),
        "multiplicity %1",
    );
}

/// A variable is reached from every task that holds it, so sharing one
/// shares its value: a variable of a mutable buffer cannot be captured by
/// two tasks.
#[test]
fn a_variable_of_an_unshareable_value_cannot_cross_into_two_tasks() {
    expect_refused(
        "unshareable",
        common::cinch_corpus::source("stm", "a_variable_of_an_unshareable_value_cannot_cross_into_two_tasks"),
        "shareable evidence",
    );
}
