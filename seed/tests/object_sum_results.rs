//! A library object publishes the unboxed-result entry of a function that
//! returns a small two-constructor sum, and a generic unit calls a
//! dictionary method with all its arguments in one saturated apply.
mod common;

use cinch::driver::{DriverOptions, Mode};
use cinch::repr::Class;
use cinch::specialize::ObjectRoot;
use std::path::{Path, PathBuf};
use std::process::Command;

fn library(tag: &str, roots: Vec<ObjectRoot>) -> (PathBuf, PathBuf) {
    let source = common::cinch_corpus::source("object_sum_results", "library_publishes_unboxed_sum_result_entry");
    let dir = common::project(tag, &[("Library.cinch", source)]);
    let object = dir.join("library.o");
    let opts = DriverOptions { object_roots: roots, ..Default::default() };
    common::drive_opts(Mode::EmitObject, &dir, "Library.cinch", Some(object.clone()), &opts).unwrap();
    (dir, object)
}

fn unit_row(object: &Path, symbol: &str) -> serde_json::Value {
    let metadata: serde_json::Value = serde_json::from_str(&common::object_metadata(object)).unwrap();
    metadata["units"].as_array().unwrap().iter()
        .find(|row| row["symbol"] == symbol)
        .unwrap_or_else(|| panic!("no unit row for {symbol}"))
        .clone()
}

/// The self-hosted emitter writes symbol bytes as `\XX` escapes.
fn decode_llvm_escapes(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|pair| u8::from_str_radix(pair, 16).ok());
            if let Some(byte) = hex.filter(|byte| byte.is_ascii_graphic() || *byte == b' ') {
                out.push(byte as char);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// The body of the LLVM function whose definition line names `symbol`.
fn function_body<'a>(ir: &'a str, symbol: &str) -> &'a str {
    let needle = format!("@\"{symbol}\"(");
    let start = ir.lines()
        .scan(0, |offset, line| { let at = *offset; *offset += line.len() + 1; Some((at, line)) })
        .find(|(_, line)| line.starts_with("define ") && line.contains(&needle))
        .map(|(at, _)| at)
        .unwrap_or_else(|| panic!("no definition of {symbol}"));
    let end = ir[start..].find("\n}").expect("function end");
    &ir[start..start + end]
}

#[test]
fn library_publishes_unboxed_sum_result_entry() {
    let root = ObjectRoot::Unit { symbol: "Library.checked-pred".into(), classes: vec![] };
    let (dir, object) = library("object_sum_result_row", vec![root]);
    let row = unit_row(&object, "Library.checked-pred");
    assert_eq!(row["result"], "O", "{row}");
    let sum = &row["sum_result"];
    assert_eq!(sum["entry"], "Library.checked-pred#cc", "{row}");
    assert_eq!(sum["words"], 1, "{row}");
    let arms = sum["arms"].as_array().unwrap_or_else(|| panic!("no arms in {row}"));
    assert_eq!(arms.len(), 2, "{row}");
    // Arms are in tag order; a constructor is named by its unit symbol,
    // with the representation classes of a specialised unit after `@`.
    let constructor = |arm: &serde_json::Value| arm["constructor"].as_str().unwrap().split('@').next().unwrap().to_owned();
    assert!(arms[0]["tag"].as_u64() < arms[1]["tag"].as_u64(), "{row}");
    let (none, some) = if arms[0]["fields"].as_array().unwrap().is_empty() { (&arms[0], &arms[1]) } else { (&arms[1], &arms[0]) };
    assert!(constructor(none).ends_with(".None"), "{row}");
    assert_eq!(none["fields"], serde_json::json!([]), "{row}");
    assert!(constructor(some).ends_with(".Some"), "{row}");
    assert_eq!(some["fields"], serde_json::json!(["R"]), "{row}");
    // The published entry is a defined external symbol of the object.
    let ir = decode_llvm_escapes(&std::fs::read_to_string(object.with_extension("ll")).expect("object IR"));
    let entry = function_body(&ir, "Library.checked-pred#cc");
    assert!(entry.lines().next().unwrap().contains("{ i8, i64 }"), "{entry}");
    common::cleanup(&dir);
}

#[test]
fn generic_unit_calls_a_dictionary_method_with_one_saturated_apply() {
    // The Rust seed emits curried dictionary calls through `__apply`; the
    // self-hosted emitter selects the method slot and calls it directly.
    if common::external_frontend::configured().expect("check frontend").is_some() {
        return;
    }
    let root = ObjectRoot::Unit { symbol: "Library.larger".into(), classes: vec![Class::TObj] };
    let (dir, object) = library("object_saturated_method_apply", vec![root]);
    let ir = std::fs::read_to_string(object.with_extension("ll")).expect("object IR");
    let applies: Vec<&str> = ir.lines()
        .skip_while(|line| !(line.starts_with("define ") && line.contains("Library.larger@T")))
        .take_while(|line| *line != "}")
        .filter(|line| line.contains("__apply("))
        .collect();
    assert_eq!(applies.len(), 1, "{applies:#?}");
    assert!(applies[0].contains("i64 2,"), "{applies:#?}");
    common::cleanup(&dir);
}

/// Build a client of the base library and run it under the leak checker.
fn run_client(case: &str, expected: i32) {
    let source = common::cinch_corpus::source("object_sum_results", case);
    let dir = common::project(case, &[("Main.cinch", source)]);
    let bin = dir.join("prog");
    common::drive(Mode::Build, &dir, "Main.cinch", Some(bin.clone())).expect("build");
    let output = Command::new(&bin)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "64M")
        .output()
        .expect("run");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(expected), "{stderr}");
    assert!(stderr.contains("live=0") && stderr.contains("leaked=0"), "{stderr}");
    common::cleanup(&dir);
}

#[test]
fn client_scrutinises_imported_option_result() {
    run_client("client_scrutinises_imported_option_result", 42);
}

#[test]
fn client_owns_counted_payload_of_imported_option_result() {
    run_client("client_owns_counted_payload_of_imported_option_result", 0);
}
