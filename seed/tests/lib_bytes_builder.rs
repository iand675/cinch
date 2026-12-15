//! Regression tests for `Data.BytesBuilder` capacity overflow handling,
//! slice bounds checks without `I64` wraparound, and `BytesSink` streaming.
mod common;

/// Build an isolated consumer exercising `Data.BytesBuilder` via the selected frontend.
fn build_probe(main: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Main.cinch"), main).unwrap();
    let exe = common::build_executable(directory.path(), "Main.cinch", "bytes-builder-probe")
        .unwrap_or_else(|e| panic!("build_probe failed: {e}"));
    (directory, exe)
}

/// Assert that an overflowing `BytesBuilder` or `BytesSink` capacity request exits 73 (`exhausted: heap`).
fn assert_exhausts_heap(label: &str, main: &str) {
    let (_dir, exe) = build_probe(main);
    let output = std::process::Command::new(&exe)
        .env("CINCH_HEAP_LIMIT", "64M")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run bytes-builder overflow probe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(73),
        "{label}: expected exit 73 (exhausted: heap), got {:?}; stdout={:?}; stderr:\n{stderr}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
    );
    assert!(
        stderr.contains("cinch: exhausted: heap"),
        "{label}: expected 'cinch: exhausted: heap' in stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains("corrupt"),
        "{label}: unexpected corrupt panic in stderr:\n{stderr}"
    );
}

#[test]
fn bytes_builder_overflow_exhausts_heap_cleanly() {
    assert_exhausts_heap(
        "bb-reserve-overflow",
        common::cinch_corpus::source("lib_bytes_builder", "bytes_builder_overflow_exhausts_heap_cleanly"),
    );

    assert_exhausts_heap(
        "bb-push-repeat-overflow",
        common::cinch_corpus::source("lib_bytes_builder", "bytes_builder_overflow_exhausts_heap_cleanly_2"),
    );

    assert_exhausts_heap(
        "bb-with-headroom-overflow",
        common::cinch_corpus::source("lib_bytes_builder", "bytes_builder_overflow_exhausts_heap_cleanly_3"),
    );

    assert_exhausts_heap(
        "bb-reserve-front-overflow",
        common::cinch_corpus::source("lib_bytes_builder", "bytes_builder_overflow_exhausts_heap_cleanly_4"),
    );

    assert_exhausts_heap(
        "bb-sink-chunk-overflow",
        common::cinch_corpus::source("lib_bytes_builder", "bytes_builder_overflow_exhausts_heap_cleanly_5"),
    );
}

#[test]
fn bytes_builder_slice_oob_and_sink_regression() {
    let (_dir, exe) = build_probe(
        common::cinch_corpus::source("lib_bytes_builder", "bytes_builder_slice_oob_and_sink_regression"),
    );

    let output = std::process::Command::new(&exe)
        .env("CINCH_HEAP_LIMIT", "64M")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run bytes-builder regression probe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "bytes_builder_slice_oob_and_sink_regression: exit {:?}; stderr:\n{stderr}",
        output.status.code()
    );
    assert_eq!(
        output.stdout.len(),
        600,
        "expected exactly 600 repeated 'B' bytes, got {} bytes",
        output.stdout.len()
    );
    assert!(
        output.stdout.iter().all(|&b| b == b'B'),
        "unexpected non-'B' byte in sink output"
    );
    assert!(
        stderr.contains("leaked=0"),
        "expected 'leaked=0' in stderr:\n{stderr}"
    );
}
