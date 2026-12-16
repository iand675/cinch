//! Platform layer tests (P34): the runtime clocks under the `Io r`
//! capability (decision D45's determinism rule), `Data.Path` and
//! `Effect.Fs` over a real scratch directory (write/read round trip,
//! listing, metadata, atomic rename and the named error vocabulary),
//! `Effect.Process` driving real subprocesses (args, env, stdin and
//! stdout pipes, exit codes), the Cinch test runner (the DX sample:
//! a real program that runs cases as subprocesses and reports a
//! summary), and the `Data.Set`/`Data.HashMap` perf shape (10k
//! inserts, the honest numbers printed from the program's own
//! monotonic clock). The Set/HashMap law pins themselves stay in
//! tests/prelude_split.rs and stay green beside these.
//!
//! Every program is a real `Main` compiled and run through the same
//! driver the CLI uses. Clock readings are asserted inside the
//! programs (the platform's own clock is the only honest meter), and
//! the staging probes pin that a build cannot observe the clock at
//! all.

mod common;

use common::source_frontend::{check_sources, run_source, run_source_io};
use std::path::{Path, PathBuf};
use std::time::Instant;

// ----------------------------------------------------------------
// Shared helpers
// ----------------------------------------------------------------

fn expect_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// Compile, run with `input` on the runtime's input source, and assert
/// the exit code and the captured output.
fn expect_io(name: &str, src: &str, input: &[u8], expected: i32, output: &str) {
    match run_source_io(src, input) {
        Ok((code, out)) => {
            assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}");
            assert_eq!(out, output, "{name}: expected output {output:?}, got {out:?}");
        }
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

/// A fresh scratch directory for one probe (the fs probes own their
/// listings, so each gets an empty directory).
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch_platform_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

/// A path as a Cinch string literal (the fs probes splice their
/// scratch directory into the program text).
fn lit(p: &Path) -> String {
    let mut out = String::from("\"");
    for ch in p.to_string_lossy().chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ----------------------------------------------------------------
// Clock (Effect.Clock)
// ----------------------------------------------------------------

#[test]
fn clock_readings_never_go_backwards_and_the_wall_clock_answers() {
    // The monotonic ordering pin: a chain of 1000 back-to-back pairs,
    // each read no smaller than the one before it. The wall clock
    // answers a value after the epoch.
    expect_ok(
        "clock-order",
        common::cinch_corpus::source("platform", "clock_readings_never_go_backwards_and_the_wall_clock_answers"),
        0,
    );
}

#[test]
fn timeout_cancels_a_delayed_computation() {
    // The duration/timeout probe over the P12 machinery
    // (Effect.Clock's `timeout`): a quick delayed computation runs to
    // its value within a wide deadline (`Finished 7`), and a long one
    // is cancelled at the deadline (`TimedOut`). The cancelled
    // computation observes the request at its `pollCancel` point and
    // writes `C` as its cleanup marker (the concurrency slice's
    // cancellation probe shape), and the program's own monotonic clock
    // confirms it returned long before the computation's own delay.
    expect_io(
        "timeout-cancel",
        common::cinch_corpus::source("platform", "timeout_cancels_a_delayed_computation"),
        b"",
        0,
        "C",
    );
}

#[test]
fn staging_cannot_observe_the_clock() {
    // D45's determinism rule, pinned both ways: a `stage` body is
    // pure (the capability-minting attempt is a row mismatch), and
    // even a capability-typed stage definition cannot run the clock at
    // compile time (the compile-time interpreter refuses foreign
    // calls), so a program's build output cannot depend on when it
    // compiles.
    expect_err(
        "stage-pure",
        common::cinch_corpus::source("platform", "staging_cannot_observe_the_clock"),
        common::cinch_corpus::source("platform", "staging_cannot_observe_the_clock_3"),
    );
    expect_err(
        "stage-foreign",
        common::cinch_corpus::source("platform", "staging_cannot_observe_the_clock_2"),
        "a foreign import cannot run at compile time",
    );
}

// ----------------------------------------------------------------
// Filesystem (Data.Path, Effect.Fs)
// ----------------------------------------------------------------

#[test]
fn fs_write_read_list_metadata_and_named_errors() {
    // The round trip on a real scratch directory: write, read back the
    // full content, stat the file (kind and size), list the directory
    // (the sorted ascending listing), and the named error vocabulary
    // for a missing path (`NotFound`, named in the probe). The checks
    // are one shallow definition each (the checker's per-expression
    // recursion budget on the default test thread is why).
    let dir = scratch("fs_round");
    let src = common::cinch_corpus::source("platform", "fs_write_read_list_metadata_and_named_errors");
    expect_ok(
        "fs-roundtrip",
        src.replace("__DIR__", &lit(&dir)).as_str(),
        0,
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fs_rename_is_atomic_for_the_target() {
    // The atomic rename probe: a large new content is staged in a
    // second file and renamed over the target. The target then reads
    // back as the FULL new content (the byte length and the text both
    // match: never a partial), and the staging file is gone (`NotFound`).
    // The atomicity itself is POSIX `rename`'s contract, which the
    // runtime calls; the probe pins the observable end state.
    let dir = scratch("fs_rename");
    let src = common::cinch_corpus::source("platform", "fs_rename_is_atomic_for_the_target");
    expect_ok(
        "fs-rename-atomic",
        src.replace("__DIR__", &lit(&dir)).as_str(),
        0,
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ----------------------------------------------------------------
// Processes (Effect.Process)
// ----------------------------------------------------------------

#[test]
fn process_captures_exit_code_stdout_args_and_env() {
    // A real subprocess through the pipes: arguments and environment
    // arrive (`/bin/sh` echoes both), the stdout pipe captures the
    // output, the exit code comes through (`exit 7` reports 7), and
    // stdin is fed to the child (`/bin/cat` round trips the payload).
    expect_ok(
        "process-capture",
        common::cinch_corpus::source("platform", "process_captures_exit_code_stdout_args_and_env"),
        0,
    );
}

#[test]
fn the_cinch_test_runner_reports_a_summary() {
    // The DX sample: a real Cinch test runner. It runs its cases as
    // subprocesses (args, env, exit-code and stdin cases), reports one
    // line per case and a `N passed, M failed` summary, and exits 0
    // exactly when every case passed.
    expect_io(
        "cinch-test-runner",
        common::cinch_corpus::source("platform", "the_cinch_test_runner_reports_a_summary"),
        b"",
        0,
        "case echo-args: ok\ncase env-echo: ok\ncase exit-seven: ok\ncase stdin-cat: ok\n4 passed, 0 failed\n",
    );
}

// ----------------------------------------------------------------
// Set and HashMap (Data.Set, Data.HashMap)
// ----------------------------------------------------------------

#[test]
fn set_and_hashmap_ten_thousand_inserts() {
    // The perf-shape sanity probe: 10k inserts into the balanced `Set`
    // and 10k into the tree-indexed `HashMap`, each program-timed on
    // its own monotonic clock and printed (the honest numbers are in
    // the test output). The behavioral pins stay in
    // tests/prelude_split.rs; here the shapes must stay linearithmic:
    // the bound is deliberately generous (an unbalanced rebuild of the
    // old stubs would be quadratic here), and the printed numbers are
    // the measurement.
    let src = common::cinch_corpus::source("platform", "set_and_hashmap_ten_thousand_inserts");
    let started = Instant::now();
    let (code, out) = match run_source_io(src, b"") {
        Ok(x) => x,
        Err(e) => panic!("set/hashmap perf: compilation failed: {e}"),
    };
    let wall = started.elapsed();
    assert_eq!(code, 0, "set/hashmap perf: program exited {code} (output {out:?})");
    let parse = |key: &str| -> u64 {
        let rest = out.split(key).nth(1).unwrap_or_else(|| panic!("perf output {out:?} lacks {key}"));
        rest.split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap_or_default()
            .parse()
            .unwrap_or_else(|_| panic!("perf output {out:?} lacks a number after {key}"))
    };
    let set_ms = parse("set-ms=");
    let map_ms = parse("map-ms=");
    // Honest numbers: the program's own monotonic clock over its own
    // insert phases, printed unconditionally (run with --nocapture to
    // see them on a green run).
    eprintln!("set/hashmap perf: set-ms={set_ms} map-ms={map_ms} (whole run {wall:?})");
    assert!(
        set_ms + map_ms < 60_000,
        "10k inserts should stay linearithmic: set {set_ms}ms + map {map_ms}ms is past the bound"
    );
}
