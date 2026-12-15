//! Text.Yaml: the YAML safe data subset (P37). Every test compiles a
//! real project through the CLI pipeline: the module under test
//! (`Text/Yaml.cinch`, an ordinary importable module beside the entry,
//! not a base-layer module, the P30/P31 pattern of D309) plus a
//! `Main.cinch` that exercises it.
//!
//! The Cinch program returns an exit code whose bits name the failed
//! checks (check k contributes bit 2^(k-1)), so a nonzero code is a
//! bitmask and each program stays inside the 8-bit exit status. The
//! checks are consumer-visible semantics: the structural value each
//! in-scope YAML form produces, the printer's round trip, and the named
//! refusal (kind plus the offending text in the message) of every form
//! the safe subset exists to refuse. Each program carries its own
//! structural comparison over `Json` (`same-json`), because the module
//! that owns the family's `json-eq`, `Text.Json`, is an ordinary module
//! beside the entry rather than part of the embedded family (D309), and
//! the projects here depend only on the embedded prelude plus the module
//! under test.
//!
//! One note on what "two independent copies" can be observed to mean:
//! `Json` is immutable and nothing can mutate a value through another
//! binding, so sharing between two alias sites has no observable
//! consequence. The checks pin the observable half (both sites hold the
//! anchored value, both are equal to the anchored node and to each
//! other, and the printer expands both sites into data rather than
//! emitting a reference); the copy itself is a construction fact, each
//! alias site rebuilding the spine through the module's `copy-json`.

mod common;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const YAML: &str = include_str!("../prelude/text/yaml.cinch");

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_yamltest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("Yaml.cinch", YAML), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    match common::run_executable(&dir, "Main.cinch") {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, body: &str) {
    let code = run_main(name, &program(body));
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// A test program: the shared preamble plus one `main` body.
fn program(body: &str) -> String {
    format!("{HEADER}{body}", HEADER = header_src())
}

/// The shared preamble: the imports and the assertion helpers over the
/// parsed value (`field` is the structural lookup in a `JObj` spine,
/// `arr` builds a `JArr` spine from a list).
fn header_src() -> &'static str {
    common::cinch_corpus::source("lib_yaml", "header")
}

// ----------------------------------------------------------------
// The module itself
// ----------------------------------------------------------------

/// The integration step keys the embedded family by the file's dotted
/// path (`Text/Yaml.cinch` -> `Text.Yaml`), so the module name and the
/// path must agree, and the source must parse as exactly one module with
/// the prelude's base fixity table (D42's one-module-per-file rule and
/// the D109 path-derived family key). Parsing only: this does not need
/// the embedded family to typecheck.
#[test]
fn module_parses_as_text_yaml() {
    let prelude = cinch::driver::parse_prelude(&[]).expect("the embedded prelude parses");
    let parsed = cinch::driver::parse_source(YAML, "Text/Yaml.cinch", &prelude.base, &HashMap::new())
        .expect("Text/Yaml.cinch parses");
    assert_eq!(parsed.modules.len(), 1, "one module per file");
    assert_eq!(parsed.modules[0].name.text, "Text.Yaml");
}

// ----------------------------------------------------------------
// The in-scope forms
// ----------------------------------------------------------------

#[test]
fn block_mapping_sequence_and_scalar_typing() {
    expect_ok(
        "block-forms",
        common::cinch_corpus::source("lib_yaml", "block_mapping_sequence_and_scalar_typing"),
    );
}

#[test]
fn flow_collections() {
    expect_ok(
        "flow-forms",
        common::cinch_corpus::source("lib_yaml", "flow_collections"),
    );
}

#[test]
fn quoted_scalars_comments_and_document_markers() {
    expect_ok(
        "quoted-and-markers",
        common::cinch_corpus::source("lib_yaml", "quoted_scalars_comments_and_document_markers"),
    );
}

#[test]
fn block_scalars_with_chomping() {
    expect_ok(
        "block-scalars",
        common::cinch_corpus::source("lib_yaml", "block_scalars_with_chomping"),
    );
}

/// The alias law: every alias site holds a copy of the anchored node,
/// two sites in one document each hold the value, and the printer
/// expands them (no reference survives into the printed form).
#[test]
fn anchors_and_aliases_resolve_to_copies() {
    expect_ok(
        "anchors",
        common::cinch_corpus::source("lib_yaml", "anchors_and_aliases_resolve_to_copies"),
    );
}

// ----------------------------------------------------------------
// Printing
// ----------------------------------------------------------------

#[test]
fn printer_round_trips_and_quotes_to_keep_types() {
    expect_ok(
        "printing",
        common::cinch_corpus::source("lib_yaml", "printer_round_trips_and_quotes_to_keep_types"),
    );
}

// ----------------------------------------------------------------
// The named refusals
// ----------------------------------------------------------------

/// Tags are refused before the node behind them is read, and the
/// object-constructing family (the deserialization CVE this port exists
/// to close) has its own kind.
#[test]
fn tags_and_object_tags_are_refused() {
    expect_ok(
        "tags",
        common::cinch_corpus::source("lib_yaml", "tags_and_object_tags_are_refused"),
    );
}

#[test]
fn structural_refusals_are_named() {
    expect_ok(
        "structural-refusals",
        common::cinch_corpus::source("lib_yaml", "structural_refusals_are_named"),
    );
}

#[test]
fn scalar_and_shape_refusals_are_named() {
    expect_ok(
        "scalar-refusals",
        common::cinch_corpus::source("lib_yaml", "scalar_and_shape_refusals_are_named"),
    );
}
