//! Effectful hexadecimal codecs: independent wire results, progress, snapshots and finalization.
mod common;

use serde_json::Value;

/// Create fixture input through base byte operations, independently of hexadecimal decoding.
fn bytes(hex: &str) -> String {
    let values = hex
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16)
                .unwrap()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("(bytes-from-u8s [{values}])")
}

/// Check ordinary live-memory bounds separately from the debug runtime’s freed-block quarantine.
fn run(body: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("Effect.Hex", include_str!("../prelude/effect/hex.cinch")),
        (
            "Effect.Stream",
            include_str!("../prelude/effect/stream.cinch"),
        ),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
        (
            "Data.Bytes.Word",
            include_str!("../prelude/data/bytes/word.cinch"),
        ),
    ] {
        std::fs::write(directory.path().join(format!("{name}.cinch")), source).unwrap();
    }
    let source=format!("{HELPERS}\n  -- | Run the complete effectful consumer under one runtime identity.\n  main: [IO r] Int\n  main = if ({body}) then 0 else 1\n", HELPERS = helpers_src());
    std::fs::write(directory.path().join("Main.cinch"), source).unwrap();
    let exe = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    common::build_executable_with_profile(directory.path(), "Main.cinch", &exe, &profile)
    .unwrap();
    for debug in [false, true] {
        let output = std::process::Command::new(&exe)
            .env("CINCH_RC_DEBUG", if debug { "1" } else { "0" })
            .env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_STACK_SIZE", "8M")
            // Poisoned blocks remain allocated intentionally; only the ordinary run measures live space.
            .env("CINCH_HEAP_LIMIT", if debug { "256M" } else { "32M" })
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "debug={debug}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
    }
}

/// Buffer and stream encodings agree with independent fixtures, including every dump split.
#[test]
fn hexadecimal_writers_and_dumps_match_reference_at_every_split() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/go-stdlib-vectors.json")).unwrap();
    let checks = fixture["buffers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let raw = row["hex"].as_str().unwrap();
            let encoded: String = raw
                .as_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            let dump: String = row["hex_dump"]
                .as_str()
                .unwrap()
                .as_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            format!(
                "(encoded-case {} {} && dump-splits {} {} 0)",
                bytes(raw),
                bytes(&encoded),
                bytes(raw),
                bytes(&dump)
            )
        })
        .collect::<Vec<_>>()
        .join(",\n      ");
    run(&format!("all [\n      {checks}\n    ]"));
}

/// Valid prefixes precede exact malformed-input errors across every source split and small read size.
#[test]
fn hexadecimal_readers_preserve_prefixes_offsets_and_sticky_errors() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/go-stdlib-vectors.json")).unwrap();
    let checks = fixture["hex_decodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let kind = match row["kind"].as_str().unwrap() {
                "" => 0,
                "length" => 1,
                "byte" => 2,
                other => panic!("{other}"),
            };
            format!(
                "(decode-splits {} {} {kind} {} 0)",
                bytes(row["encoded_hex"].as_str().unwrap()),
                bytes(row["decoded_hex"].as_str().unwrap()),
                row["offset"].as_i64().unwrap().max(0)
            )
        })
        .collect::<Vec<_>>()
        .join(",\n      ");
    run(&format!("all [\n      {checks}\n    ]"));
}

/// Retry odd short writes, preserve failed-sink progress, and keep failures from replaying output.
#[test]
fn hexadecimal_stream_short_writes_failures_and_finish_are_observable() {
    run("short-writes () && writer-failure () && dump-failure () && finish-state () && zero-and-source-failure () && mutable-tail () && isolated-output () && isolated-dump-tail () && generic-copy ()");
}

/// One-byte reads drain a large buffer without recopying unread surplus or retaining dead handles.
#[test]
fn hexadecimal_small_reads_keep_bounded_surplus_and_release_buffers() {
    run("large-small-reads ()");
}

/// Adapter declarations and private callbacks carry canonical language-owned documentation.
#[test]
fn hexadecimal_stream_declarations_have_canonical_documentation() {
    let parsed = cinch::cinchdoc::parse_source(
        include_str!("../prelude/effect/hex.cinch"),
        Some("Effect.Hex"),
        "Effect.Hex",
        None,
        false,
    )
    .unwrap();
    assert!(parsed.diagnostics.is_empty());
    assert!(parsed.orphans.is_empty());
    let mut declarations = Vec::new();
    cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
    for item in declarations {
        let doc = item
            .doc
            .as_ref()
            .unwrap_or_else(|| panic!("{}: missing docs", item.id));
        assert!(!doc.legacy);
        let text = doc.markdown.to_lowercase();
        assert!(!text.contains("golang") && !text.contains("go's") && !text.contains("go "));
    }
}

/// Effectful fixture consumers retain only advanced handles, so leak checks cover actual continuation lifetimes.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_hex_stream", "helpers")
}
