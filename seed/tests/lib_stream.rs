//! Byte-stream state, bounds, errors, composition and real descriptor consumers.
mod common;

use cinch::driver::Mode;

/// Compile a consumer on the generous driver stack and execute its I/O entry.
fn run(name: &str, body: &str) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("effect/stream.cinch"),
        include_str!("../prelude/effect/stream.cinch"),
    )
    .unwrap();
    std::fs::write(
        directory.path().join("effect/stream/section.cinch"),
        include_str!("../prelude/effect/stream/section.cinch"),
    )
    .unwrap();
    std::fs::write(
        directory.path().join("effect/stream/offset.cinch"),
        include_str!("../prelude/effect/stream/offset.cinch"),
    )
    .unwrap();
    let source = format!("  import data/machine\n  import data/nat\n  import data/option\n  import effect/stream\n  import prim/sys\n{body}\n");
    std::fs::write(directory.path().join("Main.cinch"), source).unwrap();
    let executable = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        cinch::check::StageMode::Refresh,
        directory.path(),
        "Main.cinch",
        Some(executable.clone()),
        &profile,
    )
    .unwrap_or_else(|error| panic!("{name}: {error}"));
    let result = std::process::Command::new(executable)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "32M")
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(0),
        "{name}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("leaked=0"),
        "{name}: missing leak evidence"
    );
}

/// A reader snapshots its input, advances explicitly, handles zero reads, and
/// returns its consumed continuation after an unsuccessful exact read.
#[test]
fn memory_readers_preserve_snapshot_cursor_and_eof_contracts() {
    run(
        "memory",
        common::cinch_corpus::source("lib_stream", "memory_readers_preserve_snapshot_cursor_and_eof_contracts"),
    );
}

/// Partial reads, concatenation, minimum reads and copy limits retain unread data.
#[test]
fn composed_readers_and_bounded_copy_keep_the_remaining_input() {
    run(
        "composition",
        common::cinch_corpus::source("lib_stream", "composed_readers_and_bounded_copy_keep_the_remaining_input"),
    );
}

/// Memory writers snapshot input and output; short writes retry the exact suffix.
#[test]
fn writers_are_persistent_and_short_writes_advance_the_suffix() {
    run(
        "writers",
        common::cinch_corpus::source("lib_stream", "writers_are_persistent_and_short_writes_advance_the_suffix"),
    );
}

/// Invalid callback counts, zero progress and invalid chunk sizes are named errors.
#[test]
fn invalid_callback_protocols_are_rejected_without_infinite_retries() {
    run(
        "protocol-errors",
        common::cinch_corpus::source("lib_stream", "invalid_callback_protocols_are_rejected_without_infinite_retries"),
    );
}

/// Tee and broadcast composition expose their advanced persistent memory sinks.
#[test]
fn tee_and_broadcast_return_observable_updated_children() {
    run(
        "tee-broadcast",
        common::cinch_corpus::source("lib_stream", "tee_and_broadcast_return_observable_updated_children"),
    );
}

/// Borrowed descriptors work against actual files and remain caller-owned.
#[test]
fn descriptor_adapters_transfer_real_files_and_preserve_ownership() {
    let directory = tempfile::tempdir().unwrap();
    let path =
        serde_json::to_string(&directory.path().join("stream.bin").to_string_lossy()).unwrap();
    run(
        "descriptors",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_stream", "descriptor_adapters_transfer_real_files_and_preserve_ownership"), &[("path", &(path).to_string())]),
    );
}

/// All declarations, including protocol helpers, carry canonical documentation.
#[test]
fn stream_documentation_is_complete_and_well_formed() {
    let parsed = cinch::cinchdoc::parse_source(
        include_str!("../prelude/effect/stream.cinch"),
        Some("Effect.Stream"),
        "effect/stream.cinch",
        None,
        false,
    )
    .unwrap();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    assert!(parsed.orphans.is_empty(), "{:?}", parsed.orphans);
    assert!(parsed.doc.is_some());
    let mut declarations = Vec::new();
    cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
    for declaration in declarations {
        assert!(
            declaration.doc.is_some(),
            "missing documentation for {}",
            declaration.id
        );
    }
}

/// Large one-byte/variable writes stay linear, preserve retained offers and return advanced failure sinks.
#[test]
fn write_all_uses_linear_fresh_windows_with_bounded_memory() {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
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
    std::fs::write(
        directory.path().join("Main.cinch"),
        include_str!("fixtures/stream-write-all-controls.cinch"),
    )
    .unwrap();
    let executable = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        cinch::check::StageMode::Refresh,
        directory.path(),
        "Main.cinch",
        Some(executable.clone()),
        &profile,
    )
    .unwrap();
    for poison in [false, true] {
        let result = std::process::Command::new(&executable)
            .env("CINCH_RC_DEBUG", if poison { "1" } else { "0" })
            .env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_HEAP_LIMIT", if poison { "256M" } else { "32M" })
            .env("CINCH_STACK_SIZE", "8M")
            .output()
            .unwrap();
        assert_eq!(
            result.status.code(),
            Some(0),
            "poison={poison}: stdout={} stderr={}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let diagnostic = String::from_utf8_lossy(&result.stderr);
        assert!(diagnostic.contains("live=0") && diagnostic.contains("leaked=0"));
    }
}

#[test]
fn positional_sources_and_seekable_sections_preserve_cursor_and_bounds() {
    run("seekable section", include_str!("fixtures/section-consumer.cinchpart"));
}

#[test]
fn positional_writes_preserve_offsets_across_short_writes_and_errors() {
    run("offset writer", include_str!("fixtures/offset-consumer.cinchpart"));
}
