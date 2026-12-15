//! Effect.Pty consumer semantics: a real pseudo-terminal round trip
//! through the real compiler pipeline.
//!
//! Each test compiles a real project: the module under test
//! (`seed/prelude/effect/pty.cinch`) written beside `Main.cinch` and
//! driven through the CLI pipeline like `runtime_net_prims.rs`. The
//! checks are a bitmask: check k contributes 2^(k-1) and `main` sums
//! them, so a nonzero exit code names the failed checks.
//!
//! The acceptance scenario: spawn `/bin/sh` in a pseudo-terminal, write
//! `echo hi\n`, read until the transcript contains `hi`, write `exit\n`,
//! wait, and assert the exit status. A pseudo-terminal echoes and may
//! interleave its input with the child's output, so the check matches on
//! the substring's presence rather than an exact buffer (the module's
//! header states the same law). The handle is linear and threaded: every
//! operation takes it and hands it back, `pty-close` consumes it, so the
//! scenario passes the value each call returned and the closed handle
//! leaves the program. A handle word the caller invented is still the
//! named error.
//!
//! The second test pins the discipline the threading buys. A program
//! that uses a handle twice, or on one branch only, or after
//! `pty-close`, is refused by the checker with the multiplicity
//! diagnostic; a program that opens a terminal and never closes it is
//! accepted, which is the honest boundary of what the discipline covers
//! (a local binder defaults to `%many`, so it cannot be annotated).

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The module under test: the `Effect.Pty` home with its intrinsic
/// declarations.
const PTY: &str = include_str!("../prelude/effect/pty.cinch");

/// Write the module under test beside `main_src` in a fresh scratch
/// project (the resolution the driver documents: a source module beside
/// the entry shadows the embedded prelude copy of the same name).
fn write_project(name: &str, main_src: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_ptytest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("Pty.cinch", PTY), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    dir
}

/// Compile the scratch project in `mode`. The checker's elaboration
/// recursion runs near the default test-thread stack, so the compile
/// happens on a thread with a generous stack (as
/// `tests/runtime_net_prims.rs` does).
fn compile(name: &str, main_src: &str, mode: Mode) -> Result<i32, String> {
    let dir = write_project(name, main_src);
    common::drive(mode, &dir, "Main.cinch", None)
}

fn run_main(name: &str, main_src: &str) -> i32 {
    match compile(name, main_src, Mode::Run) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// The checker must refuse the program, and its diagnostic must carry
/// every needle.
fn expect_refused(name: &str, main_src: &str, needles: &[&str]) {
    match compile(name, main_src, Mode::Check) {
        Ok(_) => panic!("{name}: expected the checker to refuse the program, but it checked"),
        Err(e) => {
            for n in needles {
                assert!(e.contains(n), "{name}: error {e:?} does not contain {n:?}");
            }
        }
    }
}

/// The checker must accept the program (checked, never run: these are
/// discipline probes, not scenarios).
fn expect_checks(name: &str, main_src: &str) {
    match compile(name, main_src, Mode::Check) {
        Ok(_) => {}
        Err(e) => panic!("{name}: expected the program to check, but: {e}"),
    }
}

/// A misuse probe: the module under test's imports, one declaration and
/// a pure `main`, so the only interesting thing is the declaration.
fn probe(decl: &str) -> String {
    format!(
        "\n  import data/bytes\n  import data/nat\n  import data/result\n  import effect/pty\n\n{decl}\n  main: Int\n  main = 0\n"
    )
}

/// The pseudo-terminal round trip, exit status, and named errors.
#[test]
fn pty_round_trip_exit_status_and_named_errors() {
    let src = common::cinch_corpus::source("lib_pty", "pty_round_trip_exit_status_and_named_errors");
    expect_ok("pty-round-trip", src);
}

/// The threading's guarantee: the checker refuses a handle used twice,
/// used on one branch only, or closed twice, and accepts the program
/// that opens a terminal and never closes it (the boundary the module's
/// header states).
#[test]
fn pty_threaded_handle_discipline() {
    // The pre-read handle used again: the shape the threaded signature
    // forbids, and the shape the pre-threading surface allowed.
    expect_refused(
        "pty-after-read",
        &probe(
            common::cinch_corpus::source("lib_pty", "pty_threaded_handle_discipline"),
        ),
        &["multiplicity %1", "must be used exactly once on every path"],
    );
    // Closed on one branch only: the other path drops the handle.
    expect_refused(
        "pty-close-one-branch",
        &probe(
            common::cinch_corpus::source("lib_pty", "pty_threaded_handle_discipline_2"),
        ),
        &["multiplicity %1", "unused on some path"],
    );
    // Closed twice: the second close has no handle to consume.
    expect_refused(
        "pty-double-close",
        &probe(
            common::cinch_corpus::source("lib_pty", "pty_threaded_handle_discipline_3"),
        ),
        &["multiplicity %1", "must be used exactly once on every path"],
    );
    // The honest boundary: a terminal opened and never closed checks,
    // because a local binder defaults to `%many` and cannot be
    // annotated. Closing the last handle is a caller obligation.
    expect_checks(
        "pty-never-closed",
        &probe(
            common::cinch_corpus::source("lib_pty", "pty_threaded_handle_discipline_4"),
        ),
    );
}
