//! Runtime string literals (D43's deferral closed) and string
//! immutability: a `"..."` literal in an ordinary term is the runtime
//! `String`, one shared read-only data-section constant over the
//! immutable `String` representation.
//!
//! Decisions this suite pins (unnumbered, filed alongside the closing
//! slices):
//!
//! - `String` is IMMUTABLE: no API ever exposes its backing mutably.
//!   `string-to-bytes` copies out, `string-from-bytes` copies in, the
//!   representation constructor is module-private, and mutation
//!   exists only on plain `Bytes` (the prelude `Data.String` states
//!   the contract).
//! - A literal is a TRUE data-section constant: the block header and
//!   the bytes in one shared private constant, referenced directly
//!   (zero construction, zero allocation; the emit-ir smoke shows the
//!   constant). Immutability makes the sharing semantics-transparent.
//! - The JPL rule flips honestly: a literal is NOT an allocation, so
//!   `#[no-alloc]`/`jpl` functions may use literals; the alloc-site
//!   fact fires only where construction genuinely allocates.
//! - Literal syntax reuses the lexer's escape decoding exactly (`\\`,
//!   `\"`, `\'`, `\n`, `\r`, `\t`, `\u{...}`), and the runtime bytes
//!   are that decoded string in UTF-8.
//! - The literal is a constant: the D92 evaluator runs it and a
//!   `LitFold` boundary over literal strings folds like any other
//!   constant.
//! - Staging strings are unchanged (compile-time position keeps the
//!   staging interpreter's string values).
//! - `pack :: List Char -> String` / `unpack :: String -> List Char`
//!   (Haskell's `Data.String` pair) live in the type's home;
//!   `Show Bool`/`Show Ordering` render through literals.

mod common;

use cinch::check::{check_program_multi_full, StagingCx};
use common::source_frontend::{check_sources, run_source};
use cinch::core::TargetProfile;
use cinch::driver::{parse_prelude, parse_source, Mode, StageMode};
use common::drive_with;
use cinch::Result;
use std::collections::HashMap;
use std::path::PathBuf;

fn expect_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_err(name: &str, src: &str, needles: &[&str]) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needles:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            for n in needles {
                assert!(msg.contains(n), "{name}: error {msg:?} does not contain {n:?}");
            }
        }
    }
}

/// The staging report of a checked source under `profile`.
fn check_report_profile(src: &str, profile: &TargetProfile) -> Result<cinch::check::StageReport> {
    let prelude = parse_prelude(&[])?;
    let user = parse_source(src, "<test>", &prelude.base, &HashMap::new())?;
    let mut hashes = HashMap::new();
    let mut files = HashMap::new();
    let mut fixities = prelude.fixities.clone();
    for (m, f) in &user.fixities {
        fixities.insert(m.clone(), f.clone());
    }
    for m in &user.modules {
        hashes.insert(m.name.text.clone(), String::new());
        files.insert(m.name.text.clone(), "<test>".to_string());
    }
    let mut scx = StagingCx::default();
    scx.fixities = fixities;
    scx.files = files;
    scx.entry_modules = user.modules.iter().map(|m| m.name.text.clone()).collect();
    let (_program, _ifaces, report, _diags) =
        check_program_multi_full(&prelude.modules, &user.modules, &hashes, &scx, &[], profile)?;
    Ok(report)
}

/// A temp project directory holding the given `(file, source)` pairs.
fn write_project(files: &[(&str, &str)]) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch_string_literals_{}_{}",
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (name, src) in files {
        std::fs::write(dir.join(name), src).expect("write file");
    }
    dir
}

// ---------------------------------------------------------- type and running

/// `"hello"` has type `String`: the ascription checks and the
/// concatenation and length probes run end to end. A literal is not a
/// `Bytes` value (the buffer is behind the copying `string-to-bytes`).
#[test]
fn literal_has_string_type_and_round_trips() {
    expect_ok(
        "round-trip",
        common::cinch_corpus::source("string_literals", "literal_has_string_type_and_round_trips"),
        0,
    );
    expect_err(
        "literal-is-not-bytes",
        "b: Bytes\nb = \"hello\"\nmain: Int\nmain = 0\n",
        &["type mismatch", "String", "Bytes"],
    );
}

// ------------------------------------------------------------------- escapes

/// A probe per escape class the lexer supports: the runtime bytes are
/// the lexer's decoded string in UTF-8 (`\\`, `\"`, `\'`, `\n`, `\r`,
/// `\t`, `\u{...}`), and a raw multi-byte character agrees with its
/// escape spelling.
#[test]
fn escapes_match_the_lexer() {
    expect_ok(
        "escapes",
        common::cinch_corpus::source("string_literals", "escapes_match_the_lexer"),
        0,
    );
}

/// The rejections match the lexer exactly: a raw newline (or the end of
/// input) inside a literal is unterminated, an unknown escape and a
/// non-scalar `\u{...}` are refused.
#[test]
fn lexer_rejections_match_the_lexer() {
    expect_err(
        "raw-newline",
        "  s: String\n  s = \"a\nb\"\n  main: Int\n  main = 0\n",
        &["unterminated string literal"],
    );
    expect_err(
        "unknown-escape",
        "s: String\ns = \"a\\qb\"\nmain: Int\nmain = 0\n",
        &["unknown escape sequence"],
    );
    expect_err(
        "non-scalar-escape",
        "s: String\ns = \"\\u{110000}\"\nmain: Int\nmain = 0\n",
        &["is not a Unicode scalar value"],
    );
}

// ------------------------------------------------------- equality and opacity

/// Literal equality stays byte semantics (`Eq String`/`Ord String` over
/// `string-compare`). The type is OPAQUE: the representation
/// constructor is module-private. The self-hosted frontend also matches
/// string patterns by content. The seed retains its named syntax refusal.
#[test]
fn literal_equality_stays_byte_semantics() {
    expect_ok(
        "equality",
        common::cinch_corpus::source("string_literals", "literal_equality_stays_byte_semantics"),
        0,
    );
    let pattern_source = common::cinch_corpus::source("string_literals", "literal_equality_stays_byte_semantics_2");
    if common::external_frontend::configured().unwrap().is_some() {
        expect_ok("matching-and-nonmatching-string-patterns", pattern_source, 9);
    } else {
        expect_err("literal-patterns-are-a-named-refusal", pattern_source,
            &["literal patterns are not supported in the bootstrap slice"]);
    }
    expect_err(
        "the-representation-constructor-is-private",
        "f: String -> Int\nf s = case s of\n  String b -> 1\nmain: Int\nmain = 0\n",
        &["String"],
    );
}

// ------------------------------------------------------------- constant fold

/// The literal is a constant: a collection literal over string
/// literals folds at the `LitFold` boundary to constant data (the
/// observable the boundary reports) while a construction over a
/// runtime value keeps its `from-list` call, and the folded constant
/// runs correctly.
#[test]
fn constants_fold_at_the_litfold_boundary() {
    let src = common::cinch_corpus::source("string_literals", "constants_fold_at_the_litfold_boundary");
    expect_ok("folded-list-runs", src, 0);
    let report = check_report_profile(src, &TargetProfile::native()).expect("checks");
    let folds: Vec<(String, bool)> = report
        .literal_folds
        .iter()
        .map(|f| (f.kind.clone(), f.folded))
        .collect();
    assert_eq!(
        folds,
        vec![("list".to_string(), true), ("list".to_string(), false)],
        "the literal-string list folds to a constant and the runtime one keeps its class call"
    );
}

// -------------------------------------------------------------- staging side

/// Staging strings are unchanged: a literal in compile-time position
/// keeps the staging interpreter's string value and its consumers
/// (`strNat`) run as before.
#[test]
fn staging_strings_are_unchanged() {
    let source = common::cinch_corpus::source("string_literals", "staging_strings_are_unchanged");
    expect_ok("staging-strNat", source, 42);
    for (text, diagnostic) in [("4x", "needs decimal digits"), ("-42", "rejects a negative")] {
        expect_err("invalid-staging-strNat", &source.replace(" 42 ", text), &[diagnostic]);
    }
}

// ----------------------------------------------------------- JPL no-allocation

/// The chosen rule, pinned: a string literal is a shared read-only
/// constant (no construction), so it is NOT an allocation. A
/// `#[no-alloc]` function may use literals in ordinary terms (and in
/// staging terms), and the `jpl` profile's rule 3 reports zero
/// allocation sites; the alloc-site fact fires only where construction
/// genuinely allocates (e.g. `string-from-bytes`'s copy).
#[test]
fn jpl_no_allocation_treatment_pinned() {
    let report = check_report_profile(
        common::cinch_corpus::source("string_literals", "jpl_no_allocation_treatment_pinned"),
        &TargetProfile::native(),
    )
    .expect("no-alloc accepts literals");
    for def in ["Main.greet", "Main.shout"] {
        let row = report
            .safety
            .assertions
            .iter()
            .find(|a| a.definition == def && a.attribute == "no-alloc")
            .unwrap_or_else(|| panic!("no no-alloc row for {def}: {:?}", report.safety.assertions));
        assert!(
            row.result.contains("verified (0 allocation site(s)"),
            "{def}: {:?}",
            row.result
        );
    }
    let jpl = check_report_profile(
        common::cinch_corpus::source("string_literals", "jpl_no_allocation_treatment_pinned_2"),
        &TargetProfile::jpl(),
    )
    .expect("the jpl profile accepts literals (rule 3: no allocation)");
    let row = jpl
        .safety
        .assertions
        .iter()
        .find(|a| a.definition == "Main.pick" && a.attribute == "jpl alloc=none")
        .expect("the jpl alloc row");
    assert!(
        row.result.contains("verified (0 allocation site(s)"),
        "{:?}",
        row.result
    );
}

// -------------------------------------------------------------- immutability

/// The immutability contract, pinned both ways: mutation through the
/// copied-out `Bytes` is never observed through the `String`
/// (`string-to-bytes` copies), and a buffer wrapped by
/// `string-from-bytes` can be mutated afterwards without changing the
/// string (the conversion copies in).
#[test]
fn string_backing_is_never_mutable_through_the_api() {
    expect_ok(
        "copy-discipline",
        common::cinch_corpus::source("string_literals", "string_backing_is_never_mutable_through_the_api"),
        0,
    );
}

// --------------------------------------------------------------- pack/unpack

/// `pack :: List Char -> String` and `unpack :: String -> List Char`
/// (Haskell's `Data.String` pair, in the type's home): content, both
/// round trips, and the multi-byte case.
#[test]
fn pack_unpack_round_trip() {
    expect_ok(
        "pack-unpack",
        common::cinch_corpus::source("string_literals", "pack_unpack_round_trip"),
        0,
    );
}

#[test]
fn unpack_preserves_long_mixed_width_input() {
    let text = "a¢€😀".repeat(4096);
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("string_literals", "unpack_preserves_long_mixed_width_input"), &[("text", &(text).to_string())]);
    expect_ok("unpack long UTF-8", &source, 0);
}

// --------------------------------------------------------------- Show family

/// `Show Bool` and `Show Ordering` render their fixed text through
/// literals.
#[test]
fn show_renders_bool_and_ordering() {
    expect_ok(
        "show-bool-ordering",
        common::cinch_corpus::source("string_literals", "show_renders_bool_and_ordering"),
        0,
    );
}

// ----------------------------------------------------------------- IR smoke

/// `emit-ir` a program whose literal site runs twice and run it: the
/// literal object is a shared read-only constant (the block header and
/// the bytes) referenced directly (no materialisation call), over a
/// `Bytes` round-trip probe. The literal site compiles to one constant
/// in its unit and every evaluation references it; inlining copies
/// sites like any constant, and the sharing is unobservable precisely
/// because `String` is immutable (the mutation probes pin that
/// separately).
#[test]
fn emit_ir_references_the_constant_directly() {
    let dir = write_project(&[(
        "Main.cinch",
        "#[noinline]\n\
         greet: Nat -> String\n\
         greet n = \"hello\"\n\
         main: Int\n\
         main =\n\
         \x20 let a = string-to-bytes (greet 0) in\n\
         \x20 let b = string-to-bytes (greet 1) in\n\
         \x20 if bytes-len a == 5 && bytes-len b == 5 then\n\
         \x20   if bytes-get b 4 == 111 then 0 else 2\n\
         \x20 else 1\n\
         ",
    )]);
    let ir_path = dir.join("out.ll");
    drive_with(
        Mode::EmitIr,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(ir_path.clone()),
    )
    .expect("emit-ir");
    let ir = std::fs::read_to_string(&ir_path).expect("ir text");
    let lit_lines: Vec<&str> = ir.lines().filter(|l| l.contains("c\"hello\"")).collect();
    assert!(!lit_lines.is_empty(), "the literal emits a constant");
    // A constant can have a compiler-generated name and can be shared
    // across functions. Identify the site by its use in greet's body.
    let greet = ir.lines().skip_while(|line| {
        !(line.starts_with("define ") && line.contains("Main.greet"))
    }).take_while(|line| !line.starts_with('}')).collect::<Vec<_>>().join("\n");
    let mut referenced = 0;
    for line in lit_lines {
        assert!(
            (line.contains("internal constant") || line.contains("private unnamed_addr constant"))
                && line.contains("constant { i64, ptr, i64, i64, ptr,"),
            "the literal is a private composite constant: {line}"
        );
        assert!(!line.contains("cinch_bytes_from_data"), "no materialisation: {line}");
        let (symbol, _) = line.split_once(" = ").expect("constant definition");
        if greet.contains(&format!("ptr {symbol}, i64 0, i32 1) to i64")) {
            referenced += 1;
        }
    }
    assert_eq!(referenced, 1, "greet must directly reference one literal object: {greet}");
    let code = drive_with(Mode::Run, StageMode::Refresh, &dir, "Main.cinch", None)
        .expect("run");
    assert_eq!(code, 0, "the emitted program runs");
}
