//! Aeson-mirrored JSON library (`Text.Json.Aeson`, `Text.Json.Types`, `Text.Json.Generic`,
//! `Data.Scientific`) integration tests covering:
//!   - All manual numeric instances (`Int`, `Nat`, `I8`..`I128`, `Isize`, `U8`..`U128`, `Usize`,
//!     `F32`, `F64`, `Scientific`) with boundary, overflow, fractional, and DoS-exponent checks
//!   - All manual scalar & container instances (`Bool`, `Char`, `List Char`, `String`, `Symbol`,
//!     `Unit`, `Ordering`, `Bytes`, `Option`, `Result`, `List`, `NonEmpty`, `Array`, `Set`,
//!     `Map`, `HashMap`, `Identity`, `Const`, tuples 2..5, `Value`, `Object`, `JsonArray`,
//!     `Key`, `Data.Json.Json` bridge, `ToJSONKey`/`FromJSONKey`)
//!   - Manual aeson operators (`:=`, `%=`, `@:`, `@:?`, `@:!`, `@!=`), `Parser` Functor/Applicative/
//!     Monad/Alternative, JSONPath error formatting, streaming `Encoding` agreement, pretty printing
//!   - Generic `ToJSON`/`FromJSON` deriving across all `Options` and `SumEncoding` strategies
//!   - Leak-checked native execution (`CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`, `leaked=0`)
//!
//! Routed through `common::run_executable` and `common::build_executable` so every test
//! runs identically on both the Rust seed and the self-hosted Stage 3 compiler.

mod common;

use std::path::PathBuf;
use std::process::Command;

const GENERIC_SRC: &str = include_str!("../prelude/data/generic.cinch");
const SCIENTIFIC_SRC: &str = include_str!("../prelude/data/scientific.cinch");
const ARRAY_SRC: &str = include_str!("../prelude/data/array.cinch");
const BASE64_ENC_SRC: &str = include_str!("../prelude/text/base64/encoding.cinch");
const JSON_TYPES_SRC: &str = include_str!("../prelude/text/json/types.cinch");
const JSON_GENERIC_SRC: &str = include_str!("../prelude/text/json/generic.cinch");
const JSON_AESON_SRC: &str = include_str!("../prelude/text/json/aeson.cinch");

fn write_project(name: &str, main: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_json_aeson_{}_{}_{}",
        name,
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (fname, src) in [
        ("data/generic.cinch", GENERIC_SRC),
        ("data/scientific.cinch", SCIENTIFIC_SRC),
        ("data/array.cinch", ARRAY_SRC),
        ("text/base64/encoding.cinch", BASE64_ENC_SRC),
        ("text/json/types.cinch", JSON_TYPES_SRC),
        ("text/json/generic.cinch", JSON_GENERIC_SRC),
        ("text/json/aeson.cinch", JSON_AESON_SRC),
        ("main.cinch", main),
    ] {
        std::fs::write(dir.join(fname), src).unwrap_or_else(|e| panic!("write {fname}: {e}"));
    }
    dir
}

fn run_ok(name: &str, main: &str) {
    let dir = write_project(name, main);
    let code = common::run_executable(&dir, "main.cinch")
        .unwrap_or_else(|e| panic!("{name}: compilation/run failed: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 0, "{name}: expected exit 0, got {code}");
}

#[test]
fn manual_numeric_instances_and_bounds() {
    let main = common::cinch_corpus::source("json_aeson", "manual_numeric_instances_and_bounds");
    run_ok("manual_numeric_instances_and_bounds", main);
}

#[test]
fn manual_scalars_containers_keys_and_bridge() {
    let main = common::cinch_corpus::source("json_aeson", "manual_scalars_containers_keys_and_bridge");
    run_ok("manual_scalars_containers_keys_and_bridge", main);
}

#[test]
fn manual_operators_parser_monad_and_jsonpath_errors() {
    let main = common::cinch_corpus::source("json_aeson", "manual_operators_parser_monad_and_jsonpath_errors");
    run_ok("manual_operators_parser_monad_and_jsonpath_errors", main);
}

#[test]
fn derived_json_attributes_and_all_sum_encodings_with_leak_check() {
    let main = common::cinch_corpus::source("json_aeson", "derived_json_attributes_and_all_sum_encodings_with_leak_check");
    let dir = write_project("derived_json_attributes_and_sum_encodings", main);
    let exe = common::build_executable(&dir, "main.cinch", "aeson_derived_exe")
        .unwrap_or_else(|e| panic!("build failed: {e}"));
    let output = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run aeson_derived_exe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "derived_json_attributes_and_sum_encodings exited {:?}, stderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "expected leaked=0 in stderr, got:\n{stderr}"
    );
}
