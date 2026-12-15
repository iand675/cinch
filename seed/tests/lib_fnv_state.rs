//! Independent FNV checkpoints, persistent branches and inspectable hashing streams.
mod common;

use serde_json::Value;

/// Compile actual source modules and verify normal reclamation separately from poisoned frees.
fn run(body: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        (
            "Text.Fnv.State",
            include_str!("../prelude/text/fnv/state.cinch"),
        ),
        ("Text.Fnv", include_str!("../prelude/text/fnv.cinch")),
        ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
        ("Effect.Fnv", include_str!("../prelude/effect/fnv.cinch")),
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
    std::fs::write(directory.path().join("Main.cinch"), format!("{HELPERS}\n  -- | Observe the complete fixture result under one runtime identity.\n  main: [IO r] Int\n  main = if ({body}) then 0 else 1\n", HELPERS = helpers_src())).unwrap();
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

/// Read precomputed reference observations without invoking a reference SDK during tests.
fn fixtures() -> Value {
    serde_json::from_str(include_str!("fixtures/fnv-state-vectors.json")).unwrap()
}

/// All six variants match independent digest/checkpoint bytes and resume at every split.
#[test]
fn fnv_states_match_serialized_reference_and_all_chunk_splits() {
    let checks = fixtures()["valid"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "valid-case {} {:?} {:?} {:?} {:?} {} {:?} {:?} {:?}",
                row["variant"],
                row["input"].as_str().unwrap(),
                row["digest"].as_str().unwrap(),
                row["initial"].as_str().unwrap(),
                row["saved"].as_str().unwrap(),
                row["mid"],
                row["checkpoint"].as_str().unwrap(),
                row["append_sum"].as_str().unwrap(),
                row["append_saved"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(36) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Arbitrary restored payloads preserve every high bit and use the selected recurrence order.
#[test]
fn fnv_restored_arbitrary_states_match_independent_updates() {
    let checks = fixtures()["arbitrary"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "restore-case {} {:?} {:?} {:?}",
                row["variant"],
                row["seed"].as_str().unwrap(),
                row["input"].as_str().unwrap(),
                row["digest"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(72) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Missing/wrong identifiers precede size errors, including every other variant and extra bytes.
#[test]
fn fnv_checkpoint_errors_match_independent_variant_and_length_checks() {
    let checks = fixtures()["loads"]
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
            format!(
                "load-case {} {:?} {kind}",
                row["variant"],
                row["input"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(100) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Mutation cannot affect retained hash branches, loaded states or later fresh observations.
#[test]
fn fnv_state_observations_and_inputs_do_not_create_mutable_aliases() {
    run("aliases && fnv-state-error-message InvalidFnvStateIdentifier == \"FNV state identifier does not match the selected variant\" && fnv-state-error-message (InvalidFnvStateSize 20 19) == \"FNV state requires 20 bytes; received 19\"");
}

/// Corrupt each identifier byte independently while retaining an otherwise valid complete checkpoint.
#[test]
fn fnv_checkpoint_rejects_each_corrupted_identifier_byte() {
    let checks = fixtures()["identifiers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "load-case {} {:?} 1",
                row["variant"],
                row["input"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    run(&format!("all [{}]", checks.join(",\n")));
}

/// Explicit sinks expose their advanced hash and retain it when sources fail or misuse the protocol.
#[test]
fn fnv_stream_writers_and_copies_preserve_counts_failures_and_continuations() {
    run("streams () && copy-failure () && zero-copy () && invalid-reader () && generic-writer ()");
}

/// One-byte reads keep a large input bounded in live heap and stack, under both reclamation modes.
#[test]
fn fnv_single_byte_stream_copy_releases_previous_continuations() {
    run("case fnv-copy 1 (reader-from-bytes (bytes-new 65536)) (fnv-writer fnv128a-state) of (Ok count, (source, writer)) -> count == 65536 && same (fnv-state-sum (fnv-writer-state writer)) (fnv-state-sum (fnv-state-update fnv128a-state (bytes-new 65536))); other -> False");
}

/// Every new library declaration uses canonical documentation and public prose names Cinch's contracts.
#[test]
fn fnv_state_and_stream_declarations_have_canonical_documentation() {
    for (name, source) in [
        (
            "Text.Fnv.State",
            include_str!("../prelude/text/fnv/state.cinch"),
        ),
        ("Effect.Fnv", include_str!("../prelude/effect/fnv.cinch")),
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
            assert!(!doc.legacy, "{}: use canonical docs", declaration.id);
            let text = doc.markdown.to_lowercase();
            assert!(!text.contains("golang") && !text.contains("go's") && !text.contains("go "));
        }
    }
}

fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_fnv_state", "helpers")
}
