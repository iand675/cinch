//! `Data.StringIo` consumer semantics (P40, the Ruby `StringIO` port
//! named in design/stdlib-parity-ruby.md's collections/text-utilities
//! bullet): the in-memory byte buffer and its read/write cursor.
//!
//! Each test compiles a real two-module project (the module under test
//! beside `Main.cinch`) in a fresh temp directory and runs it through
//! the same `driver` the CLI uses. The checks are the module's
//! consumer-visible semantics:
//!   write then read round trips with the cursor moved between them,
//!     including a read that overwrites at the cursor and one that
//!     extends past the end (a write leaves the cursor at its end, so
//!     the reads go through `rewind` or `seek`);
//!   `read-line` over a buffer with and without a trailing LF, over an
//!     empty buffer, and over leading LFs (one-byte lines);
//!   a read at end of buffer returning empty WITHOUT moving the cursor,
//!     the same for a zero-byte read at the start, and a read larger
//!     than what remains taking the remainder;
//!   `rewind` restoring the initial state, with the conversions' copy
//!     discipline (in and out) observable;
//!   `seek`'s named refusal past the end, and the accepted target at
//!     exactly the length;
//!   `truncate` shrinking and clamping the cursor, and its no-op above
//!     the length.
//!
//! Each check is a top-level `check-*` function returning 0 or its bit
//! and `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks: check k contributes bit 2^(k-1) and every failure
//! mode of one check shares its bit (the sub-conditions join with
//! `&&`, so one check never contributes more than one bit). The sum
//! stays inside the 8-bit exit status. The last test asserts an exact
//! nonzero bit for a false claim, so the naming is observable: a check
//! that could never fire would be a tautology.
//!
//! The checks are top-level because a `case` in a `let` binder's
//! right-hand side must indent past the binder's column under the
//! layout rules.

mod common;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const STRING_IO: &str = include_str!("../prelude/data/string-io.cinch");

/// Structural equality on `Bytes` (the prelude has no `Eq Bytes`
/// instance) plus the byte constructors and the infallible seek the
/// checks share.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_string_io", "helpers")
}

fn main_source(body: &str) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("lib_string_io", "main_source"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_n_body", &(body).to_string())])
}

/// Compile and run the two-module project in a fresh temp directory,
/// returning the program's exit code.
fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_stringio_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("StringIo.cinch", STRING_IO), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    match common::run_executable(&dir, "Main.cinch") {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_exit(name: &str, body: &str, expected: i32) {
    let code = run_main(name, &main_source(body));
    assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}");
}

#[test]
fn write_then_read_round_trips_with_interleaved_cursor_movement() {
    expect_exit(
        "string-io-roundtrip",
        common::cinch_corpus::source("lib_string_io", "write_then_read_round_trips_with_interleaved_cursor_movement"),
        0,
    );
}

#[test]
fn read_line_through_the_next_lf_with_and_without_a_terminator() {
    expect_exit(
        "string-io-readline",
        common::cinch_corpus::source("lib_string_io", "read_line_through_the_next_lf_with_and_without_a_terminator"),
        0,
    );
}

#[test]
fn read_at_end_of_buffer_is_empty_and_does_not_move_the_cursor() {
    expect_exit(
        "string-io-read-end",
        common::cinch_corpus::source("lib_string_io", "read_at_end_of_buffer_is_empty_and_does_not_move_the_cursor"),
        0,
    );
}

#[test]
fn rewind_restores_the_initial_state_and_conversions_copy() {
    expect_exit(
        "string-io-rewind",
        common::cinch_corpus::source("lib_string_io", "rewind_restores_the_initial_state_and_conversions_copy"),
        0,
    );
}

#[test]
fn seek_past_the_end_is_refused_by_name() {
    expect_exit(
        "string-io-seek",
        common::cinch_corpus::source("lib_string_io", "seek_past_the_end_is_refused_by_name"),
        0,
    );
}

#[test]
fn write_overwrites_at_the_cursor_and_truncate_clamps() {
    expect_exit(
        "string-io-write-truncate",
        common::cinch_corpus::source("lib_string_io", "write_overwrites_at_the_cursor_and_truncate_clamps"),
        0,
    );
}

#[test]
fn a_false_claim_names_exactly_its_bit() {
    // The control: the claim "a one-byte read at the start returns no
    // bytes" is FALSE, so this check fires and the exit code is exactly
    // bit 1. The naming is observable, which is what makes the zeros
    // above meaningful (a check that could never fire would be a
    // tautology).
    expect_exit(
        "string-io-bit-control",
        common::cinch_corpus::source("lib_string_io", "a_false_claim_names_exactly_its_bit"),
        1,
    );
}
