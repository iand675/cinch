//! Suffix array parity against Go's `index/suffixarray` (`tooling/suffixarray_vectors.go`):
//! construction on empty, single-byte, repeated-character, all-256-byte binary, Fibonacci,
//! Thue-Morse, English, and UTF-8 corpora; `Lookup` with negative, zero, and bounded limits;
//! sorted lookup; `FindAllIndex` regular expression scanning; snapshot immutability; versioned
//! binary serialization and corruption rejection; large-input O(n log n) performance; and
//! canonical module documentation.
mod common;

use serde_json::Value;
use std::process::Command;
use std::time::Instant;

/// Encode a byte slice as a Cinch `Bytes` literal via `bytes-from-u8s [...]`.
fn bytes_expr(bytes: &[u8]) -> String {
    let items: Vec<String> = bytes.iter().map(|b| b.to_string()).collect();
    format!("(bytes-from-u8s [{}])", items.join(", "))
}

/// Decode a hex string into bytes.
fn decode_hex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// Format a Cinch string literal.
fn string_lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Format a Cinch I64 literal.
fn int_expr(n: i64) -> String {
    if n < 0 {
        format!("(-{})", -n)
    } else {
        n.to_string()
    }
}

/// Format a Cinch `List Nat` literal.
fn nat_list(values: &[Value]) -> String {
    let items: Vec<String> = values
        .iter()
        .map(|v| v.as_u64().unwrap().to_string())
        .collect();
    format!("[{}]", items.join(", "))
}

/// Format a Cinch `List (Nat, Nat)` literal.
fn pair_list(values: &[Value]) -> String {
    let items: Vec<String> = values
        .iter()
        .map(|pair| {
            let arr = pair.as_array().unwrap();
            format!(
                "({}, {})",
                arr[0].as_u64().unwrap(),
                arr[1].as_u64().unwrap()
            )
        })
        .collect();
    format!("[{}]", items.join(", "))
}

/// Build per-corpus Cinch check functions for all reference vectors.
fn build_reference_program() -> (String, usize) {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/suffixarray-vectors.json")).unwrap();
    let corpora = fixture["corpora"].as_array().unwrap();
    assert!(!corpora.is_empty());

    let mut defs = String::new();
    let mut calls = Vec::new();
    let mut total_checks = 0usize;

    for (ci, corpus) in corpora.iter().enumerate() {
        assert!(corpus["go_roundtrip"].as_bool().unwrap());
        let data = decode_hex(corpus["data_hex"].as_str().unwrap());
        let sa = nat_list(corpus["sa"].as_array().unwrap());
        let lookups = corpus["lookups"].as_array().unwrap();
        let regexes = corpus["regexes"].as_array().unwrap();

        let mut lookup_rows = Vec::new();
        for lv in lookups {
            let pat = decode_hex(lv["pattern_hex"].as_str().unwrap());
            let limit = lv["limit"].as_i64().unwrap();
            let offsets = nat_list(lv["offsets"].as_array().unwrap());
            let sorted = nat_list(lv["sorted"].as_array().unwrap());
            let count = lv["count"].as_u64().unwrap();
            lookup_rows.push(format!(
                "check-lookup idx {} {} {} {} {}",
                bytes_expr(&pat),
                int_expr(limit),
                offsets,
                sorted,
                count
            ));
            total_checks += 1;
        }

        let mut regex_rows = Vec::new();
        for rv in regexes {
            let pat = rv["pattern"].as_str().unwrap();
            let limit = rv["limit"].as_i64().unwrap();
            let matches = pair_list(rv["matches"].as_array().unwrap());
            regex_rows.push(format!(
                "check-regex idx {} {} {}",
                string_lit(pat),
                int_expr(limit),
                matches
            ));
            total_checks += 1;
        }

        // Count corpus SA + roundtrip check.
        total_checks += 1;

        let fn_name = format!("corpus-check-{}", alpha_tag(ci));
        defs.push_str(&format!(
            "  -- | Verify corpus {name}.\n  {fn_name} :: Bool\n  {fn_name} =\n    let raw = {data_expr} in\n    let idx = suffix-array-new raw in\n    let want-sa = {sa} in\n    if not (check-sa idx raw want-sa) then False\n    else if not (check-roundtrip idx raw want-sa) then False\n    else if not (all-true [{lookups_body}]) then False\n    else all-true [{regexes_body}]\n\n",
            name = corpus["name"].as_str().unwrap(),
            data_expr = bytes_expr(&data),
            lookups_body = lookup_rows.join(", "),
            regexes_body = regex_rows.join(", "),
        ));
        calls.push(fn_name);
    }

    assert!(calls.len() < 200);
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_suffixarray", "build_reference_program"), &[("defs", &(defs).to_string()), ("calls", &(calls.join(", ")).to_string())]);
    (source, total_checks)
}

/// Encode a small index as letters (no hyphen-digit identifiers in Cinch).
fn alpha_tag(mut n: usize) -> String {
    let mut chars = Vec::new();
    loop {
        chars.push((b'a' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

/// Standard source modules needed to compile programs using Data.SuffixArray.
fn modules_with_main(main: &str) -> Vec<(&str, &str)> {
    vec![
        ("text/regex.cinch", include_str!("../prelude/text/regex.cinch")),
        (
            "data/suffix-array.cinch",
            include_str!("../prelude/data/suffix-array.cinch"),
        ),
        ("Main.cinch", main),
    ]
}

#[test]
fn suffix_array_matches_reference_vectors() {
    let (main, total_checks) = build_reference_program();
    assert!(total_checks >= 700, "expected >= 700 reference checks, got {total_checks}");
    let dir = common::project("suffixarray_vectors", &modules_with_main(&main));
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(
        code, 200,
        "exit status names first failing corpus index; 200 means all {total_checks} reference checks passed"
    );
}

#[test]
fn suffix_array_immutability_and_corruption_rejections() {
    let main = common::cinch_corpus::source("lib_suffixarray", "suffix_array_immutability_and_corruption_rejections");
    let dir = common::project("suffixarray_errors", &modules_with_main(main));
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 200, "first failing immutability/corruption check index: {code}");
}

#[test]
fn suffix_array_large_input_performance() {
    let main = common::cinch_corpus::source("lib_suffixarray", "suffix_array_large_input_performance");
    let dir = common::project("suffixarray_perf", &modules_with_main(main));
    let exe = common::build_executable(&dir, "Main.cinch", "perf_bench")
        .expect("build large-input suffixarray benchmark");
    let start = Instant::now();
    let status = Command::new(&exe)
        .status()
        .expect("run large-input suffixarray benchmark");
    let elapsed = start.elapsed();
    eprintln!(
        "suffix_array_large_input_performance: 3x 12,000-byte (const + periodic + PRNG) build + lookup + encode/decode elapsed = {:.2} ms",
        elapsed.as_secs_f64() * 1000.0
    );
    common::cleanup(&dir);
    assert_eq!(status.code(), Some(200), "large-input benchmark failed with {:?}", status.code());
    assert!(
        elapsed.as_secs_f64() < 5.0,
        "3x 12,000-byte construction & encode/decode took {:.3}s (expected well under 5s)",
        elapsed.as_secs_f64()
    );
}

#[test]
fn suffix_array_declarations_have_canonical_documentation() {
    common::assert_documented(
        "Data.SuffixArray",
        include_str!("../prelude/data/suffix-array.cinch"),
    );
}
