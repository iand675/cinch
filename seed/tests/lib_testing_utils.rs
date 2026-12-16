//! Independent Go 1.24 reference parity and unit tests for `Effect.Test.Io`,
//! `Effect.Test.Fs`, and `Effect.Test.Quick` (`testing/iotest`, `testing/fstest`,
//! `testing/quick`).
mod common;

use serde_json::Value;

/// Escape a string as a Cinch string literal.
fn cinch_str(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Format a slice of strings as a Cinch `List String`.
fn cinch_str_list(items: &[String]) -> String {
    let mut out = String::from("Nil");
    for s in items.iter().rev() {
        out = format!("(Cons {} {})", cinch_str(s), out);
    }
    out
}

/// Format a slice of u64/i64 values as a Cinch `List Nat`.
fn cinch_nat_list(items: &[u64]) -> String {
    let mut out = String::from("Nil");
    for n in items.iter().rev() {
        out = format!("(Cons {} {})", n, out);
    }
    out
}

/// Format a slice of `(name, is_dir)` pairs as a Cinch `List (String, Bool)`.
fn cinch_dir_entries(entries: &[(String, bool)]) -> String {
    let mut out = String::from("Nil");
    for (name, is_dir) in entries.iter().rev() {
        let b = if *is_dir { "True" } else { "False" };
        out = format!("(Cons ({}, {}) {})", cinch_str(name), b, out);
    }
    out
}

/// Every declaration in all three testing utility modules has canonical module-owned documentation.
#[test]
fn testing_utils_declarations_have_canonical_documentation() {
    common::assert_documented("Effect.Test.Io", include_str!("../prelude/effect/test/io.cinch"));
    common::assert_documented("Effect.Test.Fs", include_str!("../prelude/effect/test/fs.cinch"));
    common::assert_documented("Effect.Test.Quick", include_str!("../prelude/effect/test/quick.cinch"));
}

/// `Effect.Test.Io` matches every Go 1.24 `testing/iotest` vector plus logger and error checks.
#[test]
fn io_test_matches_reference_vectors() {
    let v: Value = serde_json::from_str(include_str!("fixtures/testing-utils-vectors.json")).unwrap();
    let io_v = &v["iotest"];
    let mut checks = Vec::new();

    // 1. OneByteReader vectors
    for tc in io_v["one_byte"].as_array().unwrap() {
        let inp = tc["input"].as_str().unwrap();
        let chunks: Vec<String> = tc["chunks"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect();
        checks.push(format!("check-one-byte {} {}", cinch_str(inp), cinch_str_list(&chunks)));
    }

    // 2. HalfReader vectors
    for tc in io_v["half_reader"].as_array().unwrap() {
        let inp = tc["input"].as_str().unwrap();
        let reqs: Vec<u64> = tc["requests"].as_array().unwrap().iter().map(|r| r.as_u64().unwrap()).collect();
        let chunks: Vec<String> = tc["chunks"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect();
        checks.push(format!("check-half {} {} {}", cinch_str(inp), cinch_nat_list(&reqs), cinch_str_list(&chunks)));
    }

    // 3. TimeoutReader vector
    {
        let tc = &io_v["timeout"];
        let inp = tc["input"].as_str().unwrap();
        let mut step_list = String::from("Nil");
        for st in tc["steps"].as_array().unwrap().iter().rev() {
            let req = st["request"].as_u64().unwrap();
            let data = st["data"].as_str().unwrap();
            let is_to = if st["is_timeout"].as_bool().unwrap() { "True" } else { "False" };
            let is_eof = if st["is_eof"].as_bool().unwrap() { "True" } else { "False" };
            step_list = format!("(Cons (TimeoutExpect {} {} {} {}) {})", req, cinch_str(data), is_to, is_eof, step_list);
        }
        checks.push(format!("check-timeout {} {}", cinch_str(inp), step_list));
    }

    // 4. DataErrReader vectors
    for tc in io_v["data_err"].as_array().unwrap() {
        let inp = tc["input"].as_str().unwrap();
        let wrapper = tc["wrapper"].as_str().unwrap();
        let out = tc["output"].as_str().unwrap();
        checks.push(format!("check-data-err {} {} {}", cinch_str(inp), cinch_str(wrapper), cinch_str(out)));
    }

    // 5. TruncateWriter vectors
    for tc in io_v["truncate"].as_array().unwrap() {
        let chunks: Vec<String> = tc["chunks"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect();
        let limit = tc["limit"].as_u64().unwrap();
        let reported: Vec<u64> = tc["reported"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap()).collect();
        let written = tc["written"].as_str().unwrap();
        checks.push(format!(
            "check-truncate {} {} {} {}",
            cinch_str_list(&chunks),
            limit,
            cinch_nat_list(&reported),
            cinch_str(written)
        ));
    }

    // 6. TestReader vectors
    for tc in io_v["test_reader"].as_array().unwrap() {
        let kind = tc["kind"].as_str().unwrap();
        let inp = tc["input"].as_str().unwrap();
        let expected = tc["expected"].as_str().unwrap();
        let pass = if tc["should_pass"].as_bool().unwrap() { "True" } else { "False" };
        checks.push(format!("check-test-reader {} {} {} {}", cinch_str(kind), cinch_str(inp), cinch_str(expected), pass));
    }

    // 7. Extra Cinch-specific checks: data-err-reader in test-reader, data-err error propagation,
    // err-reader, read-logger, write-logger, extra-data detection, error messages, is-timeout-error.
    checks.push("check-test-reader \"data_err\" \"lookahead payload\" \"lookahead payload\" True".to_string());
    checks.push("check-data-err-propagates-error ()".to_string());
    checks.push("check-err-reader ()".to_string());
    checks.push("check-read-logger ()".to_string());
    checks.push("check-write-logger ()".to_string());
    checks.push("check-extra-data-and-messages ()".to_string());

    let mut runner = String::from("200");
    for (idx, expr) in checks.iter().enumerate().rev() {
        runner = format!("(if {} then {} else {})", expr, runner, idx);
    }

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_testing_utils", "io_test_matches_reference_vectors"), &[("_n_IO_HELPERS", &(io_helpers_src()).to_string()), ("_n_runner", &(runner).to_string())]);

    let dir = common::project("testing-utils-io", &[
        ("effect/stream.cinch", include_str!("../prelude/effect/stream.cinch")),
        ("effect/test/io.cinch", include_str!("../prelude/effect/test/io.cinch")),
        ("Main.cinch", &main_src),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "exit status is first failing Effect.Test.Io check index; 200 = all passed");
    common::cleanup(&dir);
}

/// `Effect.Test.Fs` matches every Go 1.24 `testing/fstest` vector plus immutability and stream interop checks.
#[test]
fn fs_test_matches_reference_vectors() {
    let v: Value = serde_json::from_str(include_str!("fixtures/testing-utils-vectors.json")).unwrap();
    let fs_v = &v["fstest"];

    // Build the fixture MapFs from JSON specs
    let mut files_list = String::from("Nil");
    for spec in fs_v["files"].as_array().unwrap().iter().rev() {
        let path = spec["path"].as_str().unwrap();
        let data = spec["data"].as_str().unwrap();
        let mode = spec["mode"].as_u64().unwrap();
        let mod_time = spec["mod_time"].as_i64().unwrap();
        let is_dir = if spec["is_dir"].as_bool().unwrap() { "True" } else { "False" };
        files_list = format!(
            "(Cons ({}, MapFile (string-to-bytes {}) {} {} {}) {})",
            cinch_str(path), cinch_str(data), mode, mod_time, is_dir, files_list
        );
    }

    let mut checks = Vec::new();

    // 1. ValidPath vectors (30 cases)
    for tc in fs_v["valid_path"].as_array().unwrap() {
        let p = tc["path"].as_str().unwrap();
        let valid = if tc["valid"].as_bool().unwrap() { "True" } else { "False" };
        checks.push(format!("(fs-valid-path {} == {})", cinch_str(p), valid));
    }

    // 2. ReadFile vectors (11 cases)
    for tc in fs_v["read_file"].as_array().unwrap() {
        let p = tc["path"].as_str().unwrap();
        let data = tc["data"].as_str().unwrap();
        let err = tc["error"].as_str().unwrap();
        checks.push(format!("check-read-file fixture {} {} {}", cinch_str(p), cinch_str(data), cinch_str(err)));
    }

    // 3. Stat vectors (13 cases)
    for tc in fs_v["stat"].as_array().unwrap() {
        let p = tc["path"].as_str().unwrap();
        let name = tc["name"].as_str().unwrap();
        let size = tc["size"].as_u64().unwrap();
        let mode = tc["mode"].as_u64().unwrap();
        let is_dir = if tc["is_dir"].as_bool().unwrap() { "True" } else { "False" };
        let err = tc["error"].as_str().unwrap();
        checks.push(format!(
            "check-stat fixture {} {} {} {} {} {}",
            cinch_str(p), cinch_str(name), size, mode, is_dir, cinch_str(err)
        ));
    }

    // 4. ReadDir vectors (11 cases)
    for tc in fs_v["read_dir"].as_array().unwrap() {
        let p = tc["path"].as_str().unwrap();
        let err = tc["error"].as_str().unwrap();
        let entries: Vec<(String, bool)> = tc["entries"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .map(|e| (e["name"].as_str().unwrap().to_string(), e["is_dir"].as_bool().unwrap()))
                    .collect()
            })
            .unwrap_or_default();
        checks.push(format!("check-read-dir fixture {} {} {}", cinch_str(p), cinch_dir_entries(&entries), cinch_str(err)));
    }

    // 5. Glob vectors (16 cases)
    for tc in fs_v["glob"].as_array().unwrap() {
        let pat = tc["pattern"].as_str().unwrap();
        let matches: Vec<String> = tc["matches"].as_array().unwrap().iter().map(|m| m.as_str().unwrap().to_string()).collect();
        let err = tc["error"].as_str().unwrap();
        checks.push(format!("check-glob fixture {} {} {}", cinch_str(pat), cinch_str_list(&matches), cinch_str(err)));
    }

    // 6. Sub vectors (5 cases)
    for tc in fs_v["sub"].as_array().unwrap() {
        let dir = tc["dir"].as_str().unwrap();
        let entries: Vec<(String, bool)> = tc["entries"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .map(|e| (e["name"].as_str().unwrap().to_string(), e["is_dir"].as_bool().unwrap()))
                    .collect()
            })
            .unwrap_or_default();
        let sample_path = tc["sample_path"].as_str().unwrap();
        let sample_data = tc["sample_data"].as_str().unwrap();
        let err = tc["error"].as_str().unwrap();
        checks.push(format!(
            "check-sub fixture {} {} {} {} {}",
            cinch_str(dir), cinch_dir_entries(&entries), cinch_str(sample_path), cinch_str(sample_data), cinch_str(err)
        ));
    }

    // 7. TestFS vectors (6 cases)
    for tc in fs_v["test_fs"].as_array().unwrap() {
        let use_empty = tc["use_empty"].as_bool().unwrap();
        let expected: Vec<String> = tc["expected"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
        let pass = if tc["should_pass"].as_bool().unwrap() { "True" } else { "False" };
        let fs_expr = if use_empty { "map-fs-empty" } else { "fixture" };
        checks.push(format!("check-test-fs {} {} {}", fs_expr, cinch_str_list(&expected), pass));
    }

    // 8. Extra Cinch-specific checks: snapshot immutability, map-dir/metadata accessors,
    // map-fs-sub error cases, invalid raw key rejection in test-fs, map-fs-open-reader + test-reader interop.
    checks.push("check-fs-extra fixture".to_string());
    checks.push("check-fs-stream-interop fixture".to_string());

    let mut runner = String::from("200");
    for (idx, expr) in checks.iter().enumerate().rev() {
        runner = format!("(if {} then {} else {})", expr, runner, idx);
    }

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_testing_utils", "fs_test_matches_reference_vectors"), &[("_n_FS_HELPERS", &(fs_helpers_src()).to_string()), ("_n_files_list", &(files_list).to_string()), ("_n_runner", &(runner).to_string())]);

    let dir = common::project("testing-utils-fs", &[
        ("effect/stream.cinch", include_str!("../prelude/effect/stream.cinch")),
        ("text/path.cinch", include_str!("../prelude/text/path.cinch")),
        ("effect/test/io.cinch", include_str!("../prelude/effect/test/io.cinch")),
        ("effect/test/fs.cinch", include_str!("../prelude/effect/test/fs.cinch")),
        ("Main.cinch", &main_src),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "exit status is first failing Effect.Test.Fs check index; 200 = all passed");
    common::cleanup(&dir);
}

/// `Effect.Test.Quick` matches every Go 1.24 `testing/quick` vector plus all `Arbitrary` instances and helpers.
#[test]
fn quick_test_matches_reference_vectors() {
    let v: Value = serde_json::from_str(include_str!("fixtures/testing-utils-vectors.json")).unwrap();
    let q_v = &v["quick"]["checks"];
    let mut checks = Vec::new();

    for tc in q_v.as_array().unwrap() {
        let name = tc["name"].as_str().unwrap();
        let max_count = tc["max_count"].as_u64().unwrap();
        let pass = if tc["should_pass"].as_bool().unwrap() { "True" } else { "False" };
        let fail_count = tc["fail_count"].as_u64().unwrap();
        checks.push(format!("check-quick-vector {} {} {} {}", cinch_str(name), max_count, pass, fail_count));
    }

    // Extra Cinch-specific checks covering all Arbitrary instances, config/failure accessors,
    // arities 1/2/3, equal checks, and deterministic replay.
    checks.push("check-all-arbitrary-instances ()".to_string());
    checks.push("check-quick-config-and-failures ()".to_string());
    checks.push("check-quick-determinism ()".to_string());

    let mut runner = String::from("200");
    for (idx, expr) in checks.iter().enumerate().rev() {
        runner = format!("(if {} then {} else {})", expr, runner, idx);
    }

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_testing_utils", "quick_test_matches_reference_vectors"), &[("_n_QUICK_HELPERS", &(quick_helpers_src()).to_string()), ("_n_runner", &(runner).to_string())]);

    let dir = common::project("testing-utils-quick", &[
        ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/chacha8.cinch", include_str!("../prelude/data/chacha8.cinch")),
        ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
        ("data/rand.cinch", include_str!("../prelude/data/rand.cinch")),
        ("effect/test/quick.cinch", include_str!("../prelude/effect/test/quick.cinch")),
        ("Main.cinch", &main_src),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "exit status is first failing Effect.Test.Quick check index; 200 = all passed");
    common::cleanup(&dir);
}

fn io_helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_testing_utils", "io_helpers")
}

fn fs_helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_testing_utils", "fs_helpers")
}

fn quick_helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_testing_utils", "quick_helpers")
}
