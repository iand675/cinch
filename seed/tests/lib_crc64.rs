//! Independent CRC-64 prepared tables, persistent checkpoints and hashing streams.
mod common;

use cinch::driver::Mode;
use serde_json::Value;

/// Execute real portable source with bounded live memory and separate poisoned-free validation.
fn run(body: &str) {
    run_with_optimization(body, false);
}

/// Compile the ownership stress case explicitly with Rust's O2 driver and RC-debug capability.
/// Other cases continue to exercise the selected frontend without any fallback.
fn run_with_optimization(body: &str, optimized_rust: bool) {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("Text.Crc64", include_str!("../prelude/text/crc64.cinch")),
        (
            "Effect.Crc64",
            include_str!("../prelude/effect/crc64.cinch"),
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
    std::fs::write(directory.path().join("Main.cinch"), common::cinch_corpus::fill(&common::cinch_corpus::source("lib_crc64", "run_with_optimization"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_n_body", &(body).to_string())])).unwrap();
    let exe = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    if optimized_rust {
        let (source, output, profile) = (
            directory.path().join("Main.cinch"),
            exe.clone(),
            profile.clone(),
        );
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                cinch::driver::driver_with_profile_opts(
                    Mode::Build,
                    cinch::check::StageMode::Refresh,
                    &source,
                    Some(&output),
                    &profile,
                    &cinch::driver::DriverOptions {
                        opt_level: Some(2),
                        ..Default::default()
                    },
                )
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
    } else {
        common::drive_with_profile(
            Mode::Build,
            cinch::check::StageMode::Refresh,
            directory.path(),
            "Main.cinch",
            Some(exe.clone()),
            &profile,
        )
        .unwrap();
    }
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
    serde_json::from_str(include_str!("fixtures/crc64-state-vectors.json")).unwrap()
}

/// Every base entry, polynomial fingerprint and bounds check matches independent fixtures.
#[test]
fn crc64_tables_match_all_independent_entries_and_fingerprints() {
    for row in fixture()["tables"].as_array().unwrap() {
        let entries = row["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join(",");
        run(&format!(
            "table-case {} [{}] {:?}",
            row["poly"],
            entries,
            row["empty_saved"].as_str().unwrap()
        ));
    }
}

/// All digests, checkpoints and requested splits agree at packed-word and long-input boundaries.
#[test]
fn crc64_states_match_independent_digest_checkpoint_and_split_vectors() {
    let f = fixture();
    for batch in f["valid"].as_array().unwrap().chunks(25) {
        let poly = &batch[0]["poly"];
        assert!(batch.iter().all(|row| &row["poly"] == poly));
        let checks = batch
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
                    "valid-case {poly} table {} {} {} {:?} {:?} {} {:?} {:?} {:?} [{points}]",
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
        run(&format!(
            "let table = crc64-table {poly} in all [{}]",
            checks.join(",\n")
        ));
    }
}

/// Arbitrary previous words retain every bit through prepared and polynomial updates and restored states.
#[test]
fn crc64_arbitrary_restored_words_match_reference_updates() {
    let f = fixture();
    for batch in f["arbitrary"].as_array().unwrap().chunks(75) {
        let poly = &batch[0]["poly"];
        assert!(batch.iter().all(|row| &row["poly"] == poly));
        let checks = batch
            .iter()
            .map(|row| {
                format!(
                    "arbitrary-case {poly} table {} {} {:?} {}",
                    row["size"],
                    row["seed"],
                    row["state"].as_str().unwrap(),
                    row["word"]
                )
            })
            .collect::<Vec<_>>();
        run(&format!(
            "let table = crc64-table {poly} in all [{}]",
            checks.join(",\n")
        ));
    }
}

/// Identifier errors precede size errors, followed by table-fingerprint mismatches.
#[test]
fn crc64_checkpoint_errors_match_independent_identifier_size_and_table_checks() {
    let mut groups = std::collections::BTreeMap::<u64, Vec<String>>::new();
    for row in fixture()["loads"].as_array().unwrap() {
        let kind = match row["kind"].as_str().unwrap() {
            "" => 0,
            "identifier" => 1,
            "size" => 2,
            "table" => 3,
            other => panic!("{other}"),
        };
        groups
            .entry(row["poly"].as_u64().unwrap())
            .or_default()
            .push(format!(
                "load-case table {:?} {kind}",
                row["input"].as_str().unwrap()
            ));
    }
    let checks = groups
        .into_iter()
        .map(|(poly, checks)| {
            format!(
                "(let table = crc64-table {poly} in all [{}])",
                checks.join(",\n")
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(4) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Retained branches, mutable source buffers and fresh digest/checkpoint outputs stay independent.
#[test]
fn crc64_state_buffers_tables_and_retained_branches_are_independent() {
    run("aliases && crc64-state-error-message InvalidCrc64StateIdentifier == \"CRC-64 state identifier is invalid\" && crc64-state-error-message (InvalidCrc64StateSize 20 19) == \"CRC-64 state requires 20 bytes; received 19\" && crc64-state-error-message (Crc64StateTableMismatch 0 1) == \"CRC-64 state table does not match\"");
}

/// Explicit writes, generic adapters and copy failures retain advanced source and checksum handles.
#[test]
fn crc64_streams_preserve_hashes_and_source_continuations() {
    run("stream-cases () && failed-copy () && invalid-copy () && zero-copy ()");
}

/// One-byte stream chunks run with bounded live memory and constant stack usage.
#[test]
fn crc64_single_byte_stream_copy_is_bounded_and_releases_buffers() {
    run("case crc64-copy 1 (reader-from-bytes (bytes-new 65536)) initial of (Ok count, (source, state)) -> count == 65536 && eq-u64 (crc64-state-word state) (crc64-sum crc64-ecma (bytes-new 65536)); other -> False");
}

/// Raw block/tail reads retain ephemeral table and input owners under optimized poisoned-free execution.
#[test]
fn rust_crc64_optimized_raw_buffer_owners_survive_calls_and_tail_loops() {
    let f = fixture();
    let expected = f["valid"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["poly"].as_u64() == Some(0xC96C5795D7870F42)
                && row["size"] == 65536
                && row["fill"] == false
        })
        .unwrap()["word"]
        .as_u64()
        .unwrap();
    run_with_optimization(&format!("lifetime 100 {expected}"), true);
}

/// New public and private declarations have canonical module-owned documentation.
#[test]
fn crc64_declarations_have_canonical_documentation() {
    for (name, source) in [
        ("Text.Crc64", include_str!("../prelude/text/crc64.cinch")),
        (
            "Effect.Crc64",
            include_str!("../prelude/effect/crc64.cinch"),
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
    common::cinch_corpus::source("lib_crc64", "helpers")
}
