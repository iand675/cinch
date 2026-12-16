//! The Minitest-shaped test runner (`seed/prelude/effect/test.cinch`):
//! the case/check/report vocabulary, the assertion set, the suite run
//! and the rendered summary, exercised through the real compiler and a
//! real program.
//!
//! Every test compiles a project: the runner module's source written
//! beside the entry (the driver embeds the prelude family only, so an
//! explicit source module is what a consumer ships until integration
//! folds `Effect.Test` into the family), plus a `Main` that imports it
//! with `import effect/test` and runs a suite. The projects are driven
//! like modules.rs/observability.rs.
//!
//! What the programs pin, and where:
//!   vocabulary:  each assertion's `Pass`/`Fail` value, its label and
//!                its rendered message, including both values for
//!                `assert-eq`/`refute-eq` and multi-byte text (the
//!                assertions are VALUES, so an unequal `assert-eq` is a
//!                failure and never a fault);
//!   observation: a case's assertion count is the prefix up to and
//!                including the first failure, the failure reported is
//!                the FIRST one, and an empty body passes with zero
//!                assertions;
//!   aggregation: `run-suite (xs <> ys)` adds the counts and
//!                concatenates the failures in run order, and the empty
//!                suite renders the totals line alone;
//!   report:      the suite runs over I/O, writes one line per case and
//!                renders Minitest's summary (asserted against the
//!                program's captured stdout);
//!   refusals:    a suite without the `Io r` capability in scope, an
//!                `assert-eq` with no `Eq` instance, and an effectful
//!                case body are all refused at check time.
//!
//! The programs that need no I/O take the repo's bitmask convention
//! (check k contributes bit 2^(k-1), `main` sums them), so a nonzero
//! exit code names the failed check.

mod common;
use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The module under test, written into every project beside the entry.
const TEST_SRC: &str = include_str!("../prelude/effect/test.cinch");

/// A fresh project directory: the runner module plus the `Main`.
fn write_project(name: &str, main: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "cinch_testrunner_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("effect/test.cinch"), TEST_SRC).expect("write runner module");
    std::fs::write(dir.join("Main.cinch"), main).expect("write Main");
    dir
}

/// Compile and run a `Main`; the exit code is the program's `main`
/// result (0 when every check passed, otherwise the bitmask).
fn run_main(name: &str, main: &str) -> i32 {
    let dir = write_project(name, main);
    let code = common::drive(Mode::Run, &dir, "Main.cinch", None)
        .unwrap_or_else(|e| panic!("{name}: compilation failed: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    code
}

fn expect_exit(name: &str, main: &str, expected: i32) {
    let code = run_main(name, main);
    assert_eq!(code, expected, "{name}: check bitmask {code}");
}

/// Compile a `Main` to an executable, run it, and capture its exit code
/// and stdout.
fn build_and_run(name: &str, main: &str) -> (i32, String) {
    use std::io::Write;
    let dir = write_project(name, main);
    let exe = dir.join("program");
    let code = common::drive(Mode::Build, &dir, "Main.cinch", Some(exe.clone()))
        .unwrap_or_else(|e| panic!("{name}: compilation failed: {e}"));
    assert_eq!(code, 0, "{name}: build failed");
    let mut child = std::process::Command::new(&exe)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn {}: {e}", exe.display()));
    child
        .stdin
        .take()
        .expect("child stdin")
        .write_all(b"")
        .expect("feed input");
    let out = child.wait_with_output().expect("wait for child");
    let _ = std::fs::remove_dir_all(&dir);
    (
        out.status.code().unwrap_or(1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

/// A program expected to be refused at check time; the error text.
fn check_error(name: &str, main: &str) -> String {
    let dir = write_project(name, main);
    let res = common::drive(Mode::Check, &dir, "Main.cinch", None);
    let _ = std::fs::remove_dir_all(&dir);
    match res {
        Ok(_) => panic!("{name}: expected a check error, but the program checked"),
        Err(e) => e,
    }
}

fn expect_err(name: &str, main: &str, needle: &str) {
    let msg = check_error(name, main);
    assert!(
        msg.contains(needle),
        "{name}: error {msg:?} does not contain {needle:?}"
    );
}

// ----------------------------------------------------------------
// 1. The report: counts, the first failing assertion, the rendering
// ----------------------------------------------------------------

/// Two passing cases and one failing case. The failing case's body
/// holds a third check after the failing one, which the runner must
/// not count (the prefix law) and must not report.
#[test]
fn suite_reports_counts_and_names_the_first_failure() {
    let main = common::cinch_corpus::source("lib_test_runner", "suite_reports_counts_and_names_the_first_failure");
    let (code, out) = build_and_run("suite-report", main);
    assert_eq!(code, 0, "suite-report: check bitmask {code}");
    assert_eq!(
        out,
        concat!(
            "ok arithmetic.adds\n",
            "ok arithmetic.negates\n",
            "FAIL arithmetic.borrows\n",
            "1) arithmetic.borrows: borrow\n",
            "  expected 3, got 4\n",
            "\n",
            "3 cases, 5 assertions, 1 failures\n"
        ),
        "suite-report: rendered report mismatch"
    );
}

// ----------------------------------------------------------------
// 2. The assertion vocabulary: values, labels, rendered messages
// ----------------------------------------------------------------

/// Every assertion form and both polarities, plus the renderings: the
/// message names both values (Int and String carriers, including
/// multi-byte text) and the label survives on both verdicts. An
/// unequal `assert-eq` is a `Fail` value here, so the program runs to
/// completion instead of faulting.
#[test]
fn assertion_vocabulary_reports_instead_of_faulting() {
    let main = common::cinch_corpus::source("lib_test_runner", "assertion_vocabulary_reports_instead_of_faulting");
    expect_exit("assertion-vocabulary", main, 0);
}

// ----------------------------------------------------------------
// 3. The observation law: prefix counts, first failure, empty body
// ----------------------------------------------------------------

/// The failing case's body: two passes, the failure, then a check the
/// runner must not count (3 assertions, the failing one last in the
/// prefix). Beside it, an empty body (a vacuous pass with zero
/// assertions) and an all-passing body, and the outcome ORDER of the
/// run.
#[test]
fn assertion_count_is_the_prefix_through_the_first_failure() {
    let main = common::cinch_corpus::source("lib_test_runner", "assertion_count_is_the_prefix_through_the_first_failure");
    expect_exit("observation-law", main, 0);
}

// ----------------------------------------------------------------
// 4. Aggregation: the suite is the list's catamorphism
// ----------------------------------------------------------------

/// Counts add and failures concatenate in run order across `xs <> ys`,
/// the empty suite is an empty report, and the rendered totals line is
/// the Minitest shape for the empty, the all-passing and the failing
/// reports.
#[test]
fn suite_appends_counts_and_failures_in_run_order() {
    let main = common::cinch_corpus::source("lib_test_runner", "suite_appends_counts_and_failures_in_run_order");
    expect_exit("aggregation-law", main, 0);
}

// ----------------------------------------------------------------
// 5. Refusals
// ----------------------------------------------------------------

/// The reporting row is exactly `{IO r}`: a suite run without the
/// capability in scope is refused, never silently ambient.
#[test]
fn running_a_suite_without_the_capability_is_refused() {
    expect_err(
        "no-capability",
        common::cinch_corpus::source("lib_test_runner", "running_a_suite_without_the_capability_is_refused"),
        "capability in scope",
    );
}

/// `assert-eq` states the constraints it uses: a carrier with no `Eq`
/// instance is refused at the call, naming the class and the carrier
/// the want could not solve (the parenthesized spelling, so a broken
/// family module's own `no instance for Eq ...` error cannot satisfy
/// this pin).
#[test]
fn assert_eq_without_eq_evidence_is_refused() {
    expect_err(
        "no-eq",
        common::cinch_corpus::source("lib_test_runner", "assert_eq_without_eq_evidence_is_refused"),
        "no instance for Eq (",
    );
}

/// A case body is pure: a body that performs the runtime capability
/// contradicts the suite's declared row and is refused.
#[test]
fn an_effectful_case_body_is_refused() {
    expect_err(
        "effectful-body",
        common::cinch_corpus::source("lib_test_runner", "an_effectful_case_body_is_refused"),
        common::cinch_corpus::source("lib_test_runner", "an_effectful_case_body_is_refused_2"),
    );
}
