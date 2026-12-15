//! Effect.Signal consumer semantics: the host POSIX number table, the
//! zero-signal probe, and the named delivery errors.
//!
//! Each test compiles a real project: the module under test
//! (`seed/prelude/effect/signal.cinch`) written beside `Main.cinch`
//! and driven through the CLI pipeline like `runtime_prims.rs`. The
//! checks are a bitmask: check k contributes 2^(k-1) and `main` sums
//! them, so a nonzero exit code names the failed checks, and every
//! failure mode of one check shares its bit (total stays under 256).
//!
//! PLATFORM ASSUMPTION: the module's numbers are the HOST's POSIX table
//! (`Effect.Signal`'s header). SIGHUP 1, SIGINT 2, SIGKILL 9 and
//! SIGTERM 15 are identical on Darwin and Linux, so the strict pins
//! below are honest everywhere. `SigUsr1`/`SigUsr2` are NOT shipped:
//! their numbers differ by platform (Darwin 30/31, Linux 10/12, verified
//! with `clang -E` on the CI host) and no runtime intrinsic supplies a
//! portable mapping, so a single source spelling would send the wrong
//! signal on one platform.
//!
//! There is no `getpid` intrinsic: the current pid is read through the
//! `Effect.Process` capability (`sh -c 'echo $PPID'`), as
//! `seed/tests/runtime_prims.rs` does.

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const SIGNAL: &str = include_str!("../prelude/effect/signal.cinch");

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_signaltest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Signal.cinch"), SIGNAL).expect("write Signal");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main");
    // The checker's elaboration recursion runs near the default
    // test-thread stack; compile on a thread with a generous stack (as
    // `tests/lib_base64.rs` and `tests/runtime_prims.rs` do).
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// Every shipped signal's number agrees with the host POSIX table. The
/// four numbers are identical on Darwin and Linux (see the assumption
/// above), so these pins are strict.
#[test]
fn signal_numbers_are_the_host_posix_values() {
    expect_ok(
        "numbers",
        common::cinch_corpus::source("lib_signal", "signal_numbers_are_the_host_posix_values"),
    );
}

/// The zero-signal probe delivers nothing and reports success: against
/// this process (the pid from `sh -c 'echo $PPID'`) and against pid 0
/// (the caller's process group), `kill(pid, 0)` succeeds.
#[test]
fn signal_probe_succeeds_for_the_own_process_and_the_group() {
    expect_ok(
        "probe",
        common::cinch_corpus::source("lib_signal", "signal_probe_succeeds_for_the_own_process_and_the_group"),
    );
}

/// The two failure variants the boundary can produce: a returning `-1`
/// (here, a pid no process can hold, 2147483647, which `kill(2)` answers
/// with ESRCH) is `SignalNotDelivered`; a pid outside the host's `i32`
/// range is the runtime's `INVALID_ARGUMENT` sentinel, `SignalInvalidNumber`.
#[test]
fn signal_send_reports_named_errors_for_absent_and_out_of_range_pids() {
    expect_ok(
        "errors",
        common::cinch_corpus::source("lib_signal", "signal_send_reports_named_errors_for_absent_and_out_of_range_pids"),
    );
}
