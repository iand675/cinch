//! Independent Adler-32 segment boundaries, persistent checkpoints and hashing streams.
mod common;

use serde_json::Value;

/// Execute real portable source with bounded live memory and separate poisoned-free validation.
fn run(body: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        (
            "Text.Adler32",
            include_str!("../prelude/text/adler32.cinch"),
        ),
        (
            "Effect.Adler32",
            include_str!("../prelude/effect/adler32.cinch"),
        ),
        ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
        (
            "Effect.Stream",
            include_str!("../prelude/effect/stream.cinch"),
        ),
        (
            "Data.Bytes.Word",
            include_str!("../prelude/data/bytes/word.cinch"),
        ),
    ] {
        std::fs::write(directory.path().join(format!("{name}.cinch")), source).unwrap();
    }
    std::fs::write(directory.path().join("Main.cinch"), common::cinch_corpus::fill(&common::cinch_corpus::source("lib_adler32", "run"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_n_body", &(body).to_string())])).unwrap();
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

/// Read fixed independent results without requiring an SDK during tests.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/adler32-state-vectors.json")).unwrap()
}

/// Full digests, checkpoints and splits agree around every SIMD and 5552-byte segment boundary.
#[test]
fn adler32_states_match_independent_digest_checkpoint_and_split_vectors() {
    let checks = fixture()["valid"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let points = row["splits"]
                .as_array()
                .unwrap()
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "valid-case {} {} {} {:?} {:?} {} {:?} {:?} {:?} [{points}]",
                row["size"],
                if row["fill"].as_bool().unwrap() {
                    "True"
                } else {
                    "False"
                },
                row["word"],
                row["digest"].as_str().unwrap(),
                row["saved"].as_str().unwrap(),
                row["mid"],
                row["checkpoint"].as_str().unwrap(),
                row["append_sum"].as_str().unwrap(),
                row["append_saved"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(16) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Accepted arbitrary checkpoint payloads retain explicit wrapping, including all-ones full segments.
#[test]
fn adler32_arbitrary_restored_words_match_reference_segment_wrapping() {
    let checks = fixture()["arbitrary"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "arbitrary-case {} {} {} {:?} {}",
                row["size"],
                if row["fill"].as_bool().unwrap() {
                    "True"
                } else {
                    "False"
                },
                row["seed"],
                row["state"].as_str().unwrap(),
                row["word"]
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(72) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Version/magic errors precede exact-size errors and no invalid prefix is accepted.
#[test]
fn adler32_checkpoint_errors_match_independent_identity_and_size_checks() {
    let checks = fixture()["loads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let kind = match row["kind"].as_str().unwrap() {
                "" => 0,
                "identifier" => 1,
                "size" => 2,
                other => panic!("{other}"),
            };
            format!("load-case {:?} {kind}", row["input"].as_str().unwrap())
        })
        .collect::<Vec<_>>();
    run(&format!("all [{}]", checks.join(",\n")));
}

/// Earlier states, copied append prefixes and loaded states remain isolated from mutation.
#[test]
fn adler32_state_buffers_and_retained_branches_are_independent() {
    run("aliases && adler32-state-error-message InvalidAdler32StateIdentifier == \"Adler-32 state identifier is invalid\" && adler32-state-error-message (InvalidAdler32StateSize 8 7) == \"Adler-32 state requires 8 bytes; received 7\"");
}

/// Explicit writes, generic adapters and copy failures preserve counts and advanced handles.
#[test]
fn adler32_streams_preserve_hashes_and_source_continuations() {
    run("stream-cases () && failed-copy () && invalid-copy () && zero-copy ()");
}

/// One-byte source chunks run within ordinary live-space limits and do not grow the call stack.
#[test]
fn adler32_single_byte_stream_copy_is_bounded_and_releases_buffers() {
    run("case adler32-copy 1 (reader-from-bytes (bytes-new 65536)) adler32-state of (Ok count, (source, state)) -> count == 65536 && eq-u32 (adler32-state-word state) (adler32-sum (bytes-new 65536)); other -> False");
}

/// New public and private declarations have canonical module-owned documentation.
#[test]
fn adler32_declarations_have_canonical_documentation() {
    for (name, source) in [
        (
            "Text.Adler32",
            include_str!("../prelude/text/adler32.cinch"),
        ),
        (
            "Effect.Adler32",
            include_str!("../prelude/effect/adler32.cinch"),
        ),
    ] {
        let parsed = cinch::cinchdoc::parse_source(source, Some(name), name, None, false).unwrap();
        assert!(parsed.doc.is_some());
        assert!(parsed.diagnostics.is_empty());
        assert!(parsed.orphans.is_empty());
        let mut declarations = Vec::new();
        cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
        for declaration in declarations {
            let doc = declaration
                .doc
                .as_ref()
                .unwrap_or_else(|| panic!("{}: missing docs", declaration.id));
            assert!(!doc.legacy);
            let text = doc.markdown.to_lowercase();
            assert!(!text.contains("golang") && !text.contains("go's") && !text.contains("go "));
        }
    }
}

/// Checked consumers build input bytes from compact independent corpus descriptions.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_adler32", "helpers")
}
