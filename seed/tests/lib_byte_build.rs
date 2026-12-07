//! Fresh raw-byte construction with exact output identities and independent mutable ownership.
mod common;
use cinch::driver::Mode;
use serde_json::Value;

/// Source-only operations preserve the existing embedded buffer representation.
const BUILD: &str = include_str!("../prelude/Data/Bytes/Build.cinch");
/// Concrete consumers use opaque runtime counts and independent expected bytes.
const HELPERS: &str = include_str!("fixtures/byte-build-consumer.cinchpart");

/// Read reference observations without requiring the external generating toolchain during tests.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/byte-build-vectors.json")).unwrap()
}

/// Render complete independent repetitions and separator placement observations.
fn checks(group: &str, rows: &[Value]) -> Vec<String> {
    rows.iter()
        .map(|r| {
            if group == "repeats" {
                format!(
                    "repeat-case {} {} {} {} {}",
                    r["input"], r["count"], r["bytes"], r["hex"], r["sha256"]
                )
            } else {
                format!(
                    "join-case {} {} {} {} {} {}",
                    r["pattern"], r["cycles"], r["separator"], r["bytes"], r["hex"], r["sha256"]
                )
            }
        })
        .collect()
}

/// Compile actual source operations and check both ordinary and poisoned backing reclamation.
fn run(checks: &[String], opt_level: Option<u8>) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Data.Bytes.Build.cinch"), BUILD).unwrap();
    for (name, contents) in [
        ("Text.Hex", include_str!("../prelude/Text/Hex.cinch")),
        ("Data.Bytes.Word", include_str!("../prelude/Data/Bytes/Word.cinch")),
    ] {
        std::fs::write(directory.path().join(format!("{name}.cinch")), contents).unwrap();
    }
    let mut source = HELPERS.to_owned();
    let mut batches = Vec::new();
    for (i, batch) in checks.chunks(8).enumerate() {
        source.push_str(&format!("\n  -- | Observe independent owned-byte construction batch {i}.\n  checks{i} :: Unit -> Bool\n  checks{i} unit = all [\n{}\n    ]\n", batch.iter().map(|c| format!("    ({c})")).collect::<Vec<_>>().join(",\n")));
        batches.push(format!("checks{i} ()"));
    }
    let mut dispatch = "False".to_owned();
    for (i, name) in batches.iter().enumerate().rev() {
        dispatch = format!("if batch == \"{i}\" then {name} else {dispatch}");
    }
    source.push_str(&format!("\n  -- | Select one bounded poison-quarantine batch.\n  selected :: String -> Bool\n  selected batch = {dispatch}\n  -- | Observe one public construction batch.\n  main :: Unit ->{{IO r}} Int\n  main unit = with (io = newIO ()) in case process-args () of\n    Ok (Cons batch Nil) -> if selected batch then 0 else 1\n    other -> 2\n"));
    let input = directory.path().join("Main.cinch");
    std::fs::write(&input, source).unwrap();
    let exe = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    if let Some(level) = opt_level {
        let (entry, output) = (input.clone(), exe.clone());
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                cinch::driver::driver_with_profile_opts(
                    Mode::Build,
                    cinch::check::StageMode::Refresh,
                    &entry,
                    Some(&output),
                    &profile,
                    &cinch::driver::DriverOptions {
                        opt_level: Some(level),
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
        for batch in 0..batches.len() {
            let output = std::process::Command::new(&exe)
                .arg(batch.to_string())
                .env("CINCH_RC_DEBUG", if debug { "1" } else { "0" })
                .env("CINCH_LEAK_CHECK", "1")
                .env("CINCH_HEAP_LIMIT", if debug { "256M" } else { "32M" })
                .env("CINCH_STACK_SIZE", "8M")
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
}

/// Raw bytes, empty pieces and complete-prefix fringes match every independently generated output.
#[test]
fn owned_byte_construction_matches_independent_raw_outputs() {
    let f = fixture();
    let mut rows = checks("repeats", f["repeats"].as_array().unwrap());
    rows.extend(checks("joins", f["joins"].as_array().unwrap()));
    rows.push("alias-case ()".into());
    run(&rows, None);
}

/// Deep piece lists use bounded stack even without optimization.
#[test]
fn rust_owned_byte_construction_o0_has_bounded_stack() {
    let f = fixture();
    let rows: Vec<_> = f["joins"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["cycles"] == 16384)
        .cloned()
        .collect();
    run(&checks("joins", &rows), Some(0));
}

/// Repeated pipelines hold source owners and never retain aliases to returned mutable buffers.
#[test]
fn rust_owned_byte_construction_o2_releases_temporary_owners() {
    run(&["owners-case ()".into()], Some(2));
}

/// Every private and public implementation declaration has canonical owned documentation.
#[test]
fn owned_byte_construction_declarations_have_canonical_documentation() {
    let parsed = cinch::cinchdoc::parse_source(
        BUILD,
        Some("Data.Bytes.Build"),
        "Data.Bytes.Build",
        None,
        false,
    )
    .unwrap();
    assert!(parsed.doc.is_some());
    assert!(parsed.diagnostics.is_empty());
    assert!(parsed.orphans.is_empty());
    let mut declarations = Vec::new();
    cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
    for declaration in declarations {
        let doc = declaration
            .doc
            .as_ref()
            .unwrap_or_else(|| panic!("missing docs: {}", declaration.id));
        assert!(!doc.legacy);
        let text = doc.markdown.to_lowercase();
        assert!(!text.contains("golang") && !text.contains("go's") && !text.contains("go "));
    }
}

/// Build an isolated consumer exercising `Data.Bytes.Build` via the selected frontend.
fn build_oversized_probe(main: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Data.Bytes.Build.cinch"), BUILD).unwrap();
    std::fs::write(directory.path().join("Main.cinch"), main).unwrap();
    let exe = common::build_executable(directory.path(), "Main.cinch", "bytes-repeat-probe")
        .unwrap_or_else(|e| panic!("build_oversized_probe failed: {e}"));
    (directory, exe)
}

/// Assert that an oversized non-empty byte-buffer construction exits 73 (`exhausted: heap`).
fn assert_bytes_repeat_exhausts_heap(label: &str, main: &str) {
    let (_dir, exe) = build_oversized_probe(main);
    let output = std::process::Command::new(&exe)
        .env("CINCH_HEAP_LIMIT", "64M")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run oversized bytes-repeat probe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(73),
        "{label}: expected exit 73 (exhausted: heap), got {:?}; stderr:\n{stderr}",
        output.status.code()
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

/// Non-empty `>= 2^63` and wrapping `bytes-repeat` counts exhaust heap loudly instead of truncating to 0;
/// repeating empty bytes `u64::MAX` times still yields an empty 0-length buffer cleanly.
#[test]
fn oversized_bytes_repeat_exhausts_heap_cleanly() {
    assert_bytes_repeat_exhausts_heap(
        "repeat-2p63-a",
        r#"module Main where
  import Data.Bytes
  import Data.Bytes.Build
  import Data.Machine
  import Data.String

  main :: Unit -> Int
  main unit =
    let out = bytes-repeat 9223372036854775808 (string-to-bytes "a") in
    if eq-i64 (bytes-len-i64 out) 0 then 0 else 1
"#,
    );

    assert_bytes_repeat_exhausts_heap(
        "repeat-u64max-ab",
        r#"module Main where
  import Data.Bytes
  import Data.Bytes.Build
  import Data.Machine
  import Data.String

  main :: Unit -> Int
  main unit =
    let out = bytes-repeat 18446744073709551615 (string-to-bytes "ab") in
    if eq-i64 (bytes-len-i64 out) 0 then 0 else 1
"#,
    );

    assert_bytes_repeat_exhausts_heap(
        "repeat-2p62-ab",
        r#"module Main where
  import Data.Bytes
  import Data.Bytes.Build
  import Data.Machine
  import Data.String

  main :: Unit -> Int
  main unit =
    let out = bytes-repeat 4611686018427387904 (string-to-bytes "ab") in
    if eq-i64 (bytes-len-i64 out) 0 then 0 else 1
"#,
    );

    assert_bytes_repeat_exhausts_heap(
        "repeat-i64max-a",
        r#"module Main where
  import Data.Bytes
  import Data.Bytes.Build
  import Data.Machine
  import Data.String

  main :: Unit -> Int
  main unit =
    let out = bytes-repeat 9223372036854775807 (string-to-bytes "a") in
    if eq-i64 (bytes-len-i64 out) 0 then 0 else 1
"#,
    );

    let (_dir, exe) = build_oversized_probe(
        r#"module Main where
  import Data.Bytes
  import Data.Bytes.Build
  import Data.Machine

  main :: Unit -> Int
  main unit =
    let out = bytes-repeat 18446744073709551615 (bytes-new 0) in
    if eq-i64 (bytes-len-i64 out) 0 then 0 else 1
"#,
    );
    let output = std::process::Command::new(&exe)
        .env("CINCH_HEAP_LIMIT", "64M")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run empty bytes-repeat probe");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "repeat-u64max-empty: expected exit 0, got {:?}; stderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "repeat-u64max-empty: expected 'leaked=0' in stderr:\n{stderr}"
    );
}
