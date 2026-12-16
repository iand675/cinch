//! Text.Scan consumer semantics for the text-level additions this slice made:
//! the `string-lines`/`string-unlines` round trip (with and without a trailing
//! newline, and on the empty string), `string-unwords`, the scalar-count
//! cutters `string-split-at`/`string-take`/`string-drop`, the predicate cutters
//! `string-take-while`/`string-drop-while`, and `string-char-index-of` (pinned
//! at scalar indices, not bytes). Every case is observed through a real program
//! run, never source text: each check is a top-level declaration returning 0 or
//! its bit, and `main` sums them, so a nonzero exit code is a bitmask naming
//! the failed checks (check k contributes bit 2^(k-1)). Text.Scan is not
//! embedded in the prelude, so each program writes it beside the Main that
//! imports it, exactly as lib_shellwords.rs does; Data.String IS embedded, so
//! no copy of it is written. The checks are top-level because a `case` in a
//! `let` binder's right-hand side must indent past the binder's column under
//! the layout rules.

mod common;
use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const SCAN: &str = include_str!("../prelude/text/scan.cinch");

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_textops_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("text/scan.cinch", SCAN), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    let compiled = common::drive(Mode::Run, &dir, "Main.cinch", None);
    match compiled {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, body: &str) {
    let code = run_main(name, &program(body));
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// The shared declarations every program uses: string equality, list-of-string
/// equality, pair equality, the two `Option Nat` probes, and the digit
/// predicate the while-cutters are driven with. All top-level so a `case` never
/// sits in a `let` binder's right-hand side.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_text_ops", "helpers")
}

fn program(body: &str) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("lib_text_ops", "program"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_n_body", &(body).to_string())])
}

/// The `string-lines`/`string-unlines` round trip and the two direct inverses.
/// `string-lines` drops one trailing empty line, so `string-unlines
/// (string-lines s)` is `s` with exactly one trailing LF (and the empty string
/// round-trips the empty string).
#[test]
fn lines_unlines_round_trip() {
    expect_ok(
        "lines-unlines",
        common::cinch_corpus::source("lib_text_ops", "lines_unlines_round_trip"),
    );
}

/// `string-unwords` separates with a single space; the empty list is the empty
/// string, a singleton has no separator, and interior empty strings still take
/// their two spaces (it is a join, not a filter).
#[test]
fn unwords_joins_with_single_space() {
    expect_ok(
        "unwords",
        common::cinch_corpus::source("lib_text_ops", "unwords_joins_with_single_space"),
    );
}

/// `string-split-at` / `string-take` / `string-drop` cut at a scalar count: 0
/// puts everything in the second part, a count past the end clamps, the empty
/// string yields empty parts, and the cut is at scalar boundaries (a multi-byte
/// scalar is never split).
#[test]
fn scalar_count_cutters() {
    expect_ok(
        "count-cutters",
        common::cinch_corpus::source("lib_text_ops", "scalar_count_cutters"),
    );
}

/// `string-take-while` / `string-drop-while`: a matching run that does not
/// reach the end, one that consumes the whole string, a leading mismatch, and
/// the empty string.
#[test]
fn predicate_cutters() {
    expect_ok(
        "while-cutters",
        common::cinch_corpus::source("lib_text_ops", "predicate_cutters"),
    );
}

/// `string-char-index-of` reports the scalar index of the first occurrence,
/// `None` when the scalar is absent (including the empty string), and the index
/// counts scalars, not bytes.
#[test]
fn char_index_of_scalar_positions() {
    expect_ok(
        "char-index",
        common::cinch_corpus::source("lib_text_ops", "char_index_of_scalar_positions"),
    );
}
