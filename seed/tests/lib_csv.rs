//! CSV (`Text.Csv`) consumer semantics: the RFC 4180 dialect as the
//! module's header states it, over the real module sources.
//!
//! Each test compiles a real multi-file project: the module under test
//! plus the P30 toolkit modules it is built on (Text/Parse.cinch,
//! Text/Lex.cinch, which are not embedded in the driver the way the
//! `Data.*`/`Text.Show` family is) are written beside a `Main.cinch` in
//! a fresh temp project directory and driven through the CLI pipeline.
//! The driver call runs on a large-stack thread, the harness `json.rs`
//! uses: the checker recurses over the elaborated program, and a project
//! carrying the two toolkit modules is deeper than a default test
//! thread's stack. The checks exercise only consumer-visible semantics,
//! never source text:
//!   round trip:      `csv-parse (csv-print rows)` is `Ok rows` for
//!                    rows carrying commas, quotation marks, embedded
//!                    LF and CR, and empty fields;
//!   canonical form:  a printed document is already canonical, so
//!                    printing the parse of a print is the same text
//!                    (minimal quoting, LF terminators);
//!   the dialect:     the exact printed text of a row, the RFC 4180
//!                    examples (CRLF rows, the quoted-field example
//!                    from section 2.6) parsed field by field, and the
//!                    terminator rules (a trailing terminator adds no
//!                    row, a terminator between rows does, empty text is
//!                    no rows at all);
//!   refusals:        the named `CsvError` variants, each matched by
//!                    constructor (an unterminated quoted field, a
//!                    stray quotation mark, text after a closing
//!                    quotation mark, a bare CR, a ragged row under a
//!                    header), never by message text;
//!   header keying:   `csv-parse-with-headers` pairs each field with its
//!                    header name, and refuses a row whose field count
//!                    differs.
//!
//! Each check is a top-level `check-*` function returning 0 or its bit;
//! `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks (check k contributes bit 2^(k-1)) and any failure mode
//! of one check shares that bit, keeping the total inside the 8-bit exit
//! status. The checks are top-level because a `case` in a `let` binder's
//! right-hand side must indent past the binder's column under the layout
//! rules.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const CSV: &str = include_str!("../prelude/text/csv.cinch");
const SCAN: &str = include_str!("../prelude/text/scan.cinch");
const PARSE: &str = include_str!("../prelude/text/parse.cinch");
const LEX: &str = include_str!("../prelude/text/lex.cinch");

/// Helpers shared by the check programs: structural equality on rows of
/// fields, the refusal classifier (each `CsvError` constructor as a
/// distinct code, so a check names which refusal it observed rather than
/// that some error occurred), the header-table observers, and
/// `parse-or-empty`, which turns the refusal path into the empty
/// document so a check's failure mode stays a bit rather than a crash.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_csv", "helpers")
}

/// Compile and run one project on a thread with a large stack: the
/// checker recurses over a program's elaborated code, and a program
/// carrying the P30 toolkit (Text.Lex and Text.Parse are the biggest
/// prelude modules) is deeper than a default test thread's stack
/// (the same harness `json.rs` uses).
fn drive(entry: &Path) -> i32 {
    let dir = entry.parent().expect("entry directory");
    let file = entry.file_name().and_then(|f| f.to_str()).expect("entry file name");
    common::run_executable(dir, file).unwrap_or_else(|e| panic!("compilation failed: {e}"))
}

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_csvtest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [
        ("text/csv.cinch", CSV),
        ("text/scan.cinch", SCAN),
        ("text/parse.cinch", PARSE),
        ("text/lex.cinch", LEX),
        ("Main.cinch", main_src),
    ] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    let code = drive(&dir.join("Main.cinch"));
    let _ = std::fs::remove_dir_all(&dir);
    code
}

/// The `Main` module of a check program: the import of the module under
/// test, any extra imports a check needs, the shared helpers and the
/// program body.
fn main_module(extra_imports: &str, body: &str) -> String {
    let mut src = String::from(common::cinch_corpus::source("lib_csv", "main_module"));
    src.push_str(extra_imports);
    src.push_str(helpers_src());
    src.push('\n');
    src.push_str(body);
    src.push('\n');
    src
}

fn expect_ok_with(name: &str, extra_imports: &str, body: &str) {
    let code = run_main(name, &main_module(extra_imports, body));
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

fn expect_ok(name: &str, body: &str) {
    expect_ok_with(name, "", body);
}

#[test]
fn csv_round_trip_and_canonical_form() {
    // bit 1: a document carrying the delimiter, a quotation mark, a
    // doubled-quote field, an embedded LF, an embedded CR and empty
    // fields survives parse-of-print unchanged, and re-printing the
    // parsed document is the same text (the canonical fixed point).
    // bit 2: the dialect's exact text for a row, so a change in quoting
    // or in the terminator is a failure, not a silently different
    // document.
    expect_ok(
        "csv-round-trip",
        common::cinch_corpus::source("lib_csv", "csv_round_trip_and_canonical_form"),
    );
}

#[test]
fn csv_rfc4180_fixture_field_by_field() {
    // bit 1: RFC 4180 section 2.4's example, CRLF-terminated, parsed
    // field by field into the two expected rows.
    // bit 2: section 2.6's quoted example ("aaa","b""bb","ccc"), so the
    // doubled quotation mark decodes to one and the quoting is not part
    // of the field.
    expect_ok(
        "csv-fixture",
        common::cinch_corpus::source("lib_csv", "csv_rfc4180_fixture_field_by_field"),
    );
}

#[test]
fn csv_unterminated_quote_is_the_named_error() {
    // bit 1: an unterminated quoted field is observed as
    // CsvUnterminatedQuote, both when the text ends right after the
    // opening mark and when it ends inside a field with other scalars
    // (the same variant, so the error names the dialect rule).
    // bit 2: the error stands at the opening quotation mark, in byte
    // offset, line and column: at the start of the text, after an LF and
    // a comma, and after a two-byte scalar (U+00E9), so the offset
    // arithmetic counts bytes while the column counts scalars.
    expect_ok_with(
        "csv-unterminated",
        common::cinch_corpus::source("lib_csv", "csv_unterminated_quote_is_the_named_error_2"),
        common::cinch_corpus::source("lib_csv", "csv_unterminated_quote_is_the_named_error"),
    );
}

#[test]
fn csv_terminators_and_empty_document() {
    // bit 1: a trailing terminator closes the last row without opening
    // another (one row, three fields, in order).
    // bit 2: empty text is no rows, and printing no rows is empty text.
    // bit 4: a terminator between two rows does open one, so "a\n\n" is
    // the rows [a] and [""], while a final row with no terminator still
    // parses.
    expect_ok(
        "csv-terminators",
        common::cinch_corpus::source("lib_csv", "csv_terminators_and_empty_document"),
    );
}

#[test]
fn csv_refusals_and_header_keying() {
    // bit 1: the dialect's refusals, each matched by constructor: a
    // quotation mark in an unquoted field, text after a closing
    // quotation mark, a bare CR, and a row whose field count differs
    // from the header's (reporting the header's count); plus the
    // positive side of keying, where the pairs come out in header order.
    expect_ok(
        "csv-refusals",
        common::cinch_corpus::source("lib_csv", "csv_refusals_and_header_keying"),
    );
}
