//! Text.OptionParser consumer semantics: the declarative flag
//! specification (`List OptionSpec`) over an argv-shaped `List String`.
//!
//! Each test compiles a real project: the module under test
//! (`Text.OptionParser.cinch`) plus, for the interoperation test,
//! `Text.Args.cinch`, beside a `Main.cinch`, driven through the CLI
//! pipeline like `json.rs` (the sources are written beside the entry,
//! which is how a non-embedded family module is loaded). The programs
//! exercise only consumer-visible semantics:
//!   the argv forms (long separate, `=`-joined, short attached and
//!     separate, clusters, `--` end, lone `-` positional),
//!   the named converters (string, integer, float, boolean presence),
//!   the bindings by long name, last-occurrence-wins repetition, the
//!     positionals in order and the present flags,
//!   each named refusal (unknown option, missing argument, invalid
//!     value, ambiguous prefix, unexpected value), and
//!   the usage table containing every declared option.
//!
//! Each check is a top-level `check-*` function returning 0 or its bit;
//! `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks (check k contributes bit 2^(k-1)) and any failure mode
//! of one check shares that bit, keeping the total inside the 8-bit exit
//! status. Each test asserts exit 0, so a nonzero code names the check
//! that saw the wrong behavior. The checks are top-level because a `case`
//! in a `let` binder's right-hand side must indent past the binder's
//! column.

mod common;

use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const OPTION_PARSER: &str = include_str!("../prelude/text/option-parser.cinch");
const ARGS: &str = include_str!("../prelude/text/args.cinch");
const SCAN_SRC: &str = include_str!("../prelude/text/scan.cinch");

/// The shared option specification: a string option with a short name, an
/// integer and a float converter, two presence flags (so the present-flag
/// list has an order to pin), and a second string option, plus two
/// long-only options whose names share a prefix (`color`/`columns`) so an
/// ambiguous abbreviation is reachable.
fn specs_src() -> &'static str {
    common::cinch_corpus::source("lib_option_parser", "specs")
}

/// The observers every program shares: string comparison, the binding
/// readers over the typed accessors, list agreement, and the error
/// matchers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_option_parser", "helpers")
}

fn project_dir(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_optparser_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    dir
}

/// Compose a `Main` module: the standard imports, then `body` (specs,
/// helpers and the eight checks), then a `main` summing them.
fn main_module(extra_imports: &str, body: &str) -> String {
    let mut src =
        String::from(common::cinch_corpus::source("lib_option_parser", "main_module"));
    src.push_str(extra_imports);
    src.push_str(body);
    src.push('\n');
    src.push_str(common::cinch_corpus::source("lib_option_parser", "main_module_2"));
    src.push_str("  main = check1 + check2 + check3 + check4 + check5 + check6 + check7 + check8\n");
    src
}

/// Run a driver invocation on a thread with a large stack (the checker
/// recurses over a program's elaborated code; this module's programs are
/// deeper than a default test thread's stack allows, the same reason
/// `json.rs`/`lib_toml.rs` drive on a large stack).
fn drive(entry: &Path) -> i32 {
    let dir = entry.parent().expect("entry directory");
    let file = entry.file_name().and_then(|f| f.to_str()).expect("entry file name");
    common::drive(Mode::Run, dir, file, None).unwrap_or_else(|e| panic!("compilation failed: {e}"))
}

fn run_main(name: &str, main_src: &str, with_args: bool) -> i32 {
    let dir = project_dir(name);
    std::fs::write(dir.join("text/option-parser.cinch"), OPTION_PARSER).expect("write module");
    std::fs::write(dir.join("text/scan.cinch"), SCAN_SRC).expect("write Text.Scan");
    if with_args {
        std::fs::write(dir.join("text/args.cinch"), ARGS).expect("write Text.Args");
    }
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write main");
    drive(&dir.join("Main.cinch"))
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src, false);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

fn body(extra: &str, checks: &str) -> String {
    format!("{SPECS}\n{HELPERS}\n{extra}\n{checks}\n", HELPERS = helpers_src(), SPECS = specs_src())
}

/// The argv-form and converter program (check bit 1 name, 2 the repeated
/// integer, 4 the `=`-joined value, 8 the presence flag, 16 the
/// positionals including the option-shaped word after `--`, 32 the absent
/// option, 64 the present-flag list, 128 the float): a mixed argv with a
/// long separate option, a short attached integer, a positional, a
/// `=`-joined option, a separated long repeat of the integer (last wins),
/// a bare positional, a presence flag, an attached short float, and the
/// `--` option end whose later words are values even when they look like
/// options.
#[test]
fn argv_forms_bind_values_positionals_and_flags() {
    let checks = common::cinch_corpus::source("lib_option_parser", "argv_forms_bind_values_positionals_and_flags");
    expect_ok("forms", &main_module("", &body("", checks)));
}

/// The short-form and cluster program over its own spec (single-character
/// names for the flag, the integer and the string; check bit 1 the
/// clustered flag, 2 the attached clustered value, 4 the cluster
/// positional, 8 the attached `=`-joined short value, 16 the separated
/// short string, 32 the missing-argument refusal, 64 the unknown-short
/// refusal, 128 the lone-dash positional).
#[test]
fn short_clusters_and_short_value_forms() {
    let extra = common::cinch_corpus::source("lib_option_parser", "short_clusters_and_short_value_forms");
    let checks = common::cinch_corpus::source("lib_option_parser", "short_clusters_and_short_value_forms_2");
    expect_ok("clusters", &main_module("", &body(extra, checks)));
}

/// The named-refusal program (check bit 1 the unknown long, 2 the unknown
/// short, 4 the invalid integer, 8 the invalid float, 16 the missing
/// argument, 32 the value on a flag, 64 the ambiguous prefix with its
/// candidates and a unique prefix that resolves, 128 the error rendering):
/// unknown long and short, invalid integer and float spellings, a missing
/// argument, a value on a flag, prefix matching both ways, and the
/// rendered error text.
#[test]
fn named_error_paths_and_prefix_matching() {
    let checks = common::cinch_corpus::source("lib_option_parser", "named_error_paths_and_prefix_matching");
    expect_ok("errors", &main_module("", &body("", checks)));
}

/// The usage table and the `Text.Args` interoperation (check bit 1 a long
/// name, 2 another long name, 4 the short/long/placeholder rendering, 8 a
/// help string, 16 a converter placeholder, 32 the agreed string binding,
/// 64 the agreed integer binding, 128 the short cluster `Text.Args`
/// refuses): `option-help` names every option, the two readers agree on
/// the long words, and `Text.Args` falls through as a positional the short
/// cluster that `Text.OptionParser` accepts.
#[test]
fn help_table_and_text_args_interoperation() {
    let extra = common::cinch_corpus::source("lib_option_parser", "help_table_and_text_args_interoperation");
    let checks = common::cinch_corpus::source("lib_option_parser", "help_table_and_text_args_interoperation_2");
    let src = main_module(
        common::cinch_corpus::source("lib_option_parser", "help_table_and_text_args_interoperation_3"),
        &body(extra, checks),
    );
    let code = run_main("interop", &src, true);
    assert_eq!(code, 0, "interop: check bitmask {code}");
}
