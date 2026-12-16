//! Text.Shellwords consumer semantics: Bourne-shell-style word
//! splitting and single-quote argument escaping (the Ruby `Shellwords`
//! port curated in design/stdlib-parity-ruby.md), driven through the
//! CLI pipeline like lib_foldable.rs.
//!
//! seed/prelude/text/shellwords.cinch is not embedded in the
//! prelude, so each test writes the module beside a Main that imports
//! it explicitly (the Text.*/Effect.* family pattern). The checks pin
//! consumer-visible semantics only:
//!   split:  Ruby's documented cases (whitespace separation, single
//!           quotes literal, double-quote escapes), adjacent quoting,
//!           an unquoted backslash escaping the next scalar, and the
//!           POSIX double-quote escape set (a backslash before `$`, a
//!           backtick, `"`, backslash or a newline is dropped; every
//!           other backslash is literal);
//!   empty:  a quoted empty argument is an empty word (single-quoted
//!           and double-quoted alike), never dropped, including
//!           between words;
//!   errors: an unterminated single or double quote is the named
//!           Result error (the double-quote case includes a trailing
//!           backslash), and every other input yields words;
//!   escape: the empty string is two single quotes, an all-safe string
//!           is bare, and anything else is single-quoted with each
//!           internal single quote written as close-escaped-reopen;
//!   join:   escape each element, separate with one space;
//!   round trip: split (join (Cons s Nil)) == Ok (Cons s Nil) over
//!           hostile strings (spaces, quotes, backslashes, newline,
//!           dollar, star, backtick).
//!
//! Each check is a top-level declaration returning 0 or its bit; main
//! sums them, so a nonzero exit code is a bitmask naming the failed
//! checks (check k contributes bit 2^(k-1)).

mod common;
use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const SCAN: &str = include_str!("../prelude/text/scan.cinch");
const SHELLWORDS: &str = include_str!("../prelude/text/shellwords.cinch");

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_shellwords_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [
        ("text/scan.cinch", SCAN),
        ("text/shellwords.cinch", SHELLWORDS),
        ("Main.cinch", main_src),
    ] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// The helper declarations every program shares (list equality over
/// String, the Result-shape probes and the round-trip predicate).
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_shellwords", "helpers")
}

fn program(body: &str) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("lib_shellwords", "program"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_n_body", &(body).to_string())])
}


#[test]
fn split_canonical_and_quote_cases() {
    expect_ok(
        "split-canonical",
        &program(
            common::cinch_corpus::source("lib_shellwords", "split_canonical_and_quote_cases"),
        ),
    );
}

#[test]
fn split_preserves_empty_quoted_words() {
    expect_ok(
        "split-empty",
        &program(
            common::cinch_corpus::source("lib_shellwords", "split_preserves_empty_quoted_words"),
        ),
    );
}

#[test]
fn split_reports_unterminated_quotes_and_boundaries() {
    expect_ok(
        "split-errors",
        &program(
            common::cinch_corpus::source("lib_shellwords", "split_reports_unterminated_quotes_and_boundaries"),
        ),
    );
}

#[test]
fn escape_forms_and_join() {
    expect_ok(
        "escape-forms",
        &program(
            common::cinch_corpus::source("lib_shellwords", "escape_forms_and_join"),
        ),
    );
}

#[test]
fn escape_quotes_newlines_and_the_safe_set() {
    expect_ok(
        "escape-more",
        &program(
            common::cinch_corpus::source("lib_shellwords", "escape_quotes_newlines_and_the_safe_set"),
        ),
    );
}

#[test]
fn round_trip_over_hostile_strings() {
    expect_ok(
        "round-trip",
        &program(
            common::cinch_corpus::source("lib_shellwords", "round_trip_over_hostile_strings"),
        ),
    );
}
