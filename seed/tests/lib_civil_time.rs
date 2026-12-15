//! Civil time family tests: `Data.Time.{Weekday,Date,TimeOfDay,DateTime,Duration,Timestamp}`
//! and `Text.Time.Iso` (consolidated from the legacy `Data.Date` and `Data.Time` pair onto the
//! `Data.Time.*` `I64`/`I128` model).
//!
//! Every program is the real module sources beside a `Main`, compiled
//! and run through the same driver the CLI uses (a multi-file project,
//! since the modules are not embedded in the prelude). Each check is a
//! top-level `check-*` function returning 0 or its bit; `main` sums
//! them, so a nonzero exit code is a bitmask naming the failed checks
//! (check k contributes bit 2^(k-1), and any failure mode of one check
//! shares that bit).

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const WEEKDAY: &str = include_str!("../prelude/data/time/weekday.cinch");
const DATE: &str = include_str!("../prelude/data/time/date.cinch");
const TIME_OF_DAY: &str = include_str!("../prelude/data/time/time-of-day.cinch");
const DATE_TIME: &str = include_str!("../prelude/data/time/date-time.cinch");
const DURATION: &str = include_str!("../prelude/data/time/duration.cinch");
const TIMESTAMP: &str = include_str!("../prelude/data/time/timestamp.cinch");
const SCAN: &str = include_str!("../prelude/text/time/scan.cinch");
const ISO: &str = include_str!("../prelude/text/time/iso.cinch");

/// Compile and run a multi-module project (the civil-time and ISO
/// modules plus `Main`), returning the observed exit code.
fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_civil_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [
        ("data/time/weekday.cinch", WEEKDAY),
        ("data/time/date.cinch", DATE),
        ("data/time/time-of-day.cinch", TIME_OF_DAY),
        ("data/time/date-time.cinch", DATE_TIME),
        ("data/time/duration.cinch", DURATION),
        ("data/time/timestamp.cinch", TIMESTAMP),
        ("text/time/scan.cinch", SCAN),
        ("text/time/iso.cinch", ISO),
        ("Main.cinch", main_src),
    ] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    match common::run_executable(&dir, "Main.cinch") {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

fn expect_exit(name: &str, main_src: &str, expected: i32) {
    let code = run_main(name, main_src);
    assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}");
}

// ------------------------------------------------------------------ Date

#[test]
fn date_leap_rule_and_month_lengths() {
    expect_ok(
        "date-leap",
        common::cinch_corpus::source("lib_civil_time", "date_leap_rule_and_month_lengths"),
    );
}

#[test]
fn date_day_arithmetic_crosses_month_and_year_boundaries() {
    expect_ok(
        "date-add",
        common::cinch_corpus::source("lib_civil_time", "date_day_arithmetic_crosses_month_and_year_boundaries"),
    );
}

#[test]
fn date_weekday_and_day_of_year_against_known_anchors() {
    expect_ok(
        "date-anchors",
        common::cinch_corpus::source("lib_civil_time", "date_weekday_and_day_of_year_against_known_anchors"),
    );
}

#[test]
fn date_epoch_days_round_trip_and_differences() {
    expect_ok(
        "date-epoch",
        common::cinch_corpus::source("lib_civil_time", "date_epoch_days_round_trip_and_differences"),
    );
}

#[test]
fn date_construction_refusals_and_iso_8601() {
    expect_ok(
        "date-iso",
        common::cinch_corpus::source("lib_civil_time", "date_construction_refusals_and_iso_8601"),
    );
}

// ------------------------------------------------------------------ Time

#[test]
fn time_day_window_and_field_accessors() {
    expect_ok(
        "time-fields",
        common::cinch_corpus::source("lib_civil_time", "time_day_window_and_field_accessors"),
    );
}

#[test]
fn time_iso_8601_round_trips_and_refusals() {
    expect_ok(
        "time-iso",
        common::cinch_corpus::source("lib_civil_time", "time_iso_8601_round_trips_and_refusals"),
    );
}

#[test]
fn time_epoch_nanoseconds_durations_and_ordering() {
    expect_ok(
        "time-epoch",
        common::cinch_corpus::source("lib_civil_time", "time_epoch_nanoseconds_durations_and_ordering"),
    );
}

// ----------------------------------------------------------- the project

#[test]
fn modules_load_as_a_multi_file_project() {
    // Both civil-time modules and ISO text module beside one `Main`:
    // the imports resolve and all are usable from one program.
    expect_ok(
        "project",
        common::cinch_corpus::source("lib_civil_time", "modules_load_as_a_multi_file_project"),
    );
}

#[test]
fn a_failed_check_is_named_by_its_bit() {
    // The bitmask convention this file rests on: check k contributes
    // 2^(k-1), so a program whose third check is the only one that
    // trips exits with 4 and nothing else.
    expect_exit(
        "bit-names-the-failed-check",
        common::cinch_corpus::source("lib_civil_time", "a_failed_check_is_named_by_its_bit"),
        4,
    );
}
