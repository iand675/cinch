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
        r#"module Main where
  import Data.Bytes
  import Data.BytesBuilder
  import Data.Machine

  main :: Unit -> Int
  main unit =
    let bb = bb-reserve (bb-push-u8 (bb-new ()) 65) 9223372036854775807 in
    let (n, bb1) = bb-len bb in
    let out = bb-finish bb1 in
    if eq-i64 n 0 && eq-i64 (bytes-len-i64 out) 0 then 0 else 1
"#,
    );

    assert_exhausts_heap(
        "bb-push-repeat-overflow",
        r#"module Main where
  import Data.Bytes
  import Data.BytesBuilder
  import Data.Machine

  main :: Unit -> Int
  main unit =
    let bb = bb-push-repeat (bb-push-u8 (bb-new ()) 65) 66 9223372036854775807 in
    let (n, bb1) = bb-len bb in
    let out = bb-finish bb1 in
    if eq-i64 n 0 && eq-i64 (bytes-len-i64 out) 0 then 0 else 1
"#,
    );

    assert_exhausts_heap(
        "bb-with-headroom-overflow",
        r#"module Main where
  import Data.Bytes
  import Data.BytesBuilder
  import Data.Machine

  main :: Unit -> Int
  main unit =
    let bb = bb-with-headroom 9223372036854775800 100 in
    let (c, bb1) = bb-cap bb in
    let out = bb-finish bb1 in
    if eq-i64 c 0 && eq-i64 (bytes-len-i64 out) 0 then 0 else 1
"#,
    );

    assert_exhausts_heap(
        "bb-reserve-front-overflow",
        r#"module Main where
  import Data.Bytes
  import Data.BytesBuilder
  import Data.Machine

  main :: Unit -> Int
  main unit =
    let bb = bb-reserve-front (bb-push-u8 (bb-new ()) 65) 9223372036854775807 in
    let (n, bb1) = bb-len bb in
    let out = bb-finish bb1 in
    if eq-i64 n 0 && eq-i64 (bytes-len-i64 out) 0 then 0 else 1
"#,
    );

    assert_exhausts_heap(
        "bb-sink-chunk-overflow",
        r#"module Main where
  import Data.BytesBuilder

  main :: Unit ->{IO r} Int
  main unit = with (io = newIO ()) in
    let s0 = bb-sink-new 9223372036854775807 (\bs -> case ioWrite bs of _ -> ()) in
    let s1 = bb-sink-push-repeat s0 66 10 in
    let _ = bb-sink-finish s1 in
    0
"#,
    );
}

#[test]
fn bytes_builder_slice_oob_and_sink_regression() {
    let (_dir, exe) = build_probe(
        r#"module Main where
  import Data.Bytes
  import Data.BytesBuilder
  import Data.Machine
  import Data.String

  check-oob-slice-empty :: Unit -> Bool
  check-oob-slice-empty _ =
    let bb = bb-push-bytes-slice (bb-new ()) (string-to-bytes "abc") 9223372036854775807 5 in
    let (len, bb1) = bb-len bb in
    let out = bb-finish bb1 in
    eq-i64 len 0 && eq-i64 (bytes-len-i64 out) 0

  check-oob-slice-preserves-existing :: Unit -> Bool
  check-oob-slice-preserves-existing _ =
    let bb0 = bb-push-u8 (bb-new ()) 65 in
    let bb1 = bb-push-bytes-slice bb0 (string-to-bytes "abc") 9223372036854775807 5 in
    let bb2 = bb-push-bytes-slice bb1 (string-to-bytes "abc") 2 9223372036854775807 in
    let (len, bb3) = bb-len bb2 in
    let out = bb-finish bb3 in
    eq-i64 len 1 && eq-i64 (bytes-len-i64 out) 1 && (if 1 <= bytes-len-i64 out then eq-u8 (bytes-get-u8-at out 0) 65 else False)

  check-valid-headroom-and-front-growth :: Unit -> Bool
  check-valid-headroom-and-front-growth _ =
    let bb0 = bb-with-headroom 4 4 in
    let bb1 = bb-push-repeat bb0 66 0 in
    let bb2 = bb-push-repeat bb1 66 (-7) in
    let bb3 = bb-push-bytes bb2 (string-to-bytes "CD") in
    let bb4 = bb-reserve-front bb3 40 in
    let bb5 = bb-prepend-bytes bb4 (string-to-bytes "AB") in
    let bb6 = bb-prepend-u8 bb5 42 in
    let out = bb-finish bb6 in
    eq-i64 (bytes-len-i64 out) 5 &&
      (if 5 <= bytes-len-i64 out then
        eq-u8 (bytes-get-u8-at out 0) 42 &&
        eq-u8 (bytes-get-u8-at out 1) 65 &&
        eq-u8 (bytes-get-u8-at out 2) 66 &&
        eq-u8 (bytes-get-u8-at out 3) 67 &&
        eq-u8 (bytes-get-u8-at out 4) 68
      else False)

  main :: Unit ->{IO r} Int
  main unit = with (io = newIO ()) in
    if not (check-oob-slice-empty ()) then 1
    else if not (check-oob-slice-preserves-existing ()) then 2
    else if not (check-valid-headroom-and-front-growth ()) then 3
    else
      let _ = with-bytes-sink 256 (\bs -> case ioWrite bs of _ -> ()) (\s0 ->
        let s1 = bb-sink-push-bytes-slice s0 (string-to-bytes "abc") 9223372036854775807 5 in
        let s2 = bb-sink-push-bytes-slice s1 (string-to-bytes "abc") 9223372036854775807 300 in
        let s3 = bb-sink-push-repeat s2 66 0 in
        let s4 = bb-sink-push-repeat s3 66 (-5) in
        bb-sink-push-repeat s4 66 600) in
      0
"#,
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
