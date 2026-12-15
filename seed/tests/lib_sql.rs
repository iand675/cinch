//! End-to-end tests for `Data.Sql` and `Effect.Sql`:
//! pure SQL value model, NULLs, column metadata, isolation levels, tx options,
//! named parameters, errors, typed row scanning, connection pooling limits,
//! reuse, idle eviction, `SqlDbStats`, prepared statements, transactions
//! (commit/rollback/double-finish/read-only), `SqlErrNoRows`, `SqlErrBadConn`
//! retries, `SqlErrSkip` fallback, concurrent multi-task pool contention,
//! leak-free reference counting, and canonical documentation.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Build a project with `Data.Sql`, `Effect.Sql`, and `Main.cinch` and run it
/// with reference counting + leak detection (plain and `rc_debug` builds).
fn run_clean(tag: &str, main_src: &str, rc_debug: bool) {
    let dir = common::project(tag, &[
        ("data/sql.cinch", include_str!("../prelude/data/sql.cinch")),
        ("effect/sql.cinch", include_str!("../prelude/effect/sql.cinch")),
        ("Main.cinch", main_src),
    ]);
    let exe = dir.join(if rc_debug { "sql_prog_dbg" } else { "sql_prog" });
    let profile = TargetProfile {
        reclaim: true,
        rc_debug,
        ..TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));

    let out = run_with_timeout(&exe, rc_debug);
    let code = out.status.code();
    assert_eq!(
        code,
        Some(200),
        "{tag} (rc_debug={rc_debug}): expected exit 200 (all checks passed), got {code:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let leaked = parse_leaked(&out);
    assert_eq!(
        leaked,
        0,
        "{tag} (rc_debug={rc_debug}): leaked {leaked} blocks\nstderr: {}",
        String::from_utf8_lossy(&out.stderr),
    );
    common::cleanup(&dir);
}

fn run_with_timeout(exe: &Path, rc_debug: bool) -> Output {
    let mut cmd = Command::new(exe);
    cmd.env("CINCH_HEAP_LIMIT", "512M")
        .env("CINCH_LEAK_CHECK", "1")
        .env_remove("CINCH_ALLOC_STATS")
        .env("CINCH_THREADS", "4");
    if rc_debug {
        cmd.env("CINCH_RC_DEBUG", "1");
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn sql test binary");
    let start = Instant::now();
    while child.try_wait().expect("poll sql test binary").is_none() {
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            panic!("sql test timed out: {:?}", child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().expect("collect sql test output")
}

fn parse_leaked(out: &Output) -> u64 {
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

/// Every declaration in `Data.Sql` and `Effect.Sql` has canonical module-owned documentation.
#[test]
fn sql_declarations_have_canonical_documentation() {
    common::assert_documented("Data.Sql", include_str!("../prelude/data/sql.cinch"));
    common::assert_documented("Effect.Sql", include_str!("../prelude/effect/sql.cinch"));
}

/// Pure `Data.Sql` tests: values, named args, isolation levels, tx options,
/// column metadata, exec results, errors, immutable rows, and typed scanners.
#[test]
fn data_sql_pure_model_and_scanners() {
    run_clean("sql_pure", pure_test_src(), false);
    run_clean("sql_pure_dbg", pure_test_src(), true);
}

/// Full `Effect.Sql` lifecycle: CRUD, named/positional params, NULLs, all scalar
/// types, `QueryRow`/`SqlErrNoRows`, streaming cursors, prepared statements,
/// transactions (commit, rollback, double-finish, read-only, tx statements).
#[test]
fn effect_sql_lifecycle_stmts_and_tx() {
    run_clean("sql_lifecycle", lifecycle_test_src(), false);
    run_clean("sql_lifecycle_dbg", lifecycle_test_src(), true);
}

/// Connection pooling: lazy open, reuse, `SetMaxIdleConns`, `SetMaxOpenConns`,
/// idle eviction, `SqlDbStats`, pool close, `SqlErrBadConn` retries, `SqlErrSkip`
/// fallback, and driver errors.
#[test]
fn effect_sql_pooling_retries_and_errors() {
    run_clean("sql_pool", pool_and_errors_test_src(), false);
    run_clean("sql_pool_dbg", pool_and_errors_test_src(), true);
}

/// Concurrent multi-task queries and blocking `max-open-conns` pool contention
/// over shared `SqlPoolGate` and `SqlMemoryStore`, leak-free under RC debug.
#[test]
fn effect_sql_concurrent_pool_and_contention() {
    run_clean("sql_concurrent", concurrent_test_src(), false);
    run_clean("sql_concurrent_dbg", concurrent_test_src(), true);
}

fn pure_test_src() -> &'static str {
    common::cinch_corpus::source("lib_sql", "pure_test")
}

fn lifecycle_test_src() -> &'static str {
    common::cinch_corpus::source("lib_sql", "effect_sql_lifecycle_stmts_and_tx")
}

fn pool_and_errors_test_src() -> &'static str {
    common::cinch_corpus::source("lib_sql", "effect_sql_pooling_retries_and_errors")
}

fn concurrent_test_src() -> &'static str {
    common::cinch_corpus::source("lib_sql", "effect_sql_concurrent_pool_and_contention")
}
