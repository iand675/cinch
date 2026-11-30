//! Configurable byte Base64: independent wire/error fixtures, alias isolation and stream continuations.
mod common;

use serde_json::Value;

fn b64_flag(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

fn b64_numbers(values: &[Value]) -> String {
    let parts: Vec<String> = values.iter().map(|v| v.to_string()).collect();
    format!("[{}]", parts.join(","))
}

fn b64_quoted(value: &str) -> String {
    serde_json::to_string(value).unwrap()
}

fn hex_decode_bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn hex_encode_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn b64_configuration(fixture: &Value) -> String {
    let mut entries = vec![
        "base64-standard-encoding".to_owned(),
        "(base64-strict base64-standard-encoding)".to_owned(),
        "base64-url-encoding".to_owned(),
        "base64-raw-standard-encoding".to_owned(),
        "(base64-strict base64-raw-url-encoding)".to_owned(),
    ];
    for scheme in &fixture["schemes"].as_array().unwrap()[5..] {
        let padding_num = scheme["padding"].as_i64().unwrap();
        let padding = if padding_num == -1 {
            "None".to_owned()
        } else {
            format!("(Some {padding_num})")
        };
        entries.push(format!(
            "(custom {} {padding} {})",
            b64_quoted(scheme["alphabet"].as_str().unwrap()),
            b64_flag(scheme["strict"].as_bool().unwrap())
        ));
    }
    let mut lines = vec![
        "  -- | Select each independent fixture's exact public encoding configuration.".to_owned(),
        "  configuration :: Nat -> Base64Encoding".to_owned(),
        "  configuration n =".to_owned(),
    ];
    for (i, entry) in entries[..entries.len() - 1].iter().enumerate() {
        let kw = if i == 0 { "if" } else { "else if" };
        lines.push(format!("    {kw} n == {i} then {entry}"));
    }
    lines.push(format!("    else {}", entries.last().unwrap()));
    lines.push(String::new());
    lines.join("\n")
}

/// Project a fixed offline fixture group without requiring a reference SDK during tests.
fn case_source(name: &str) -> String {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/base64-encoding-vectors.json")).unwrap();
    let mut checks: Vec<String> = Vec::new();
    if let Some(rest) = name.strip_prefix("valid-") {
        let index: u64 = rest.parse().unwrap();
        for row in fixture["valid"].as_array().unwrap() {
            if row["config"].as_u64() != Some(index) {
                continue;
            }
            let size = row["size"].as_u64().unwrap();
            let enc = if size <= 257 {
                row["encoder_splits"].as_array().unwrap().as_slice()
            } else {
                &[]
            };
            let dec = if size <= 257 {
                row["decoder_splits"].as_array().unwrap().as_slice()
            } else {
                &[]
            };
            checks.push(format!(
                "valid (configuration {index}) {size} {} {} {} {} {} {}",
                b64_quoted(row["encoded"].as_str().unwrap()),
                row["fingerprint"],
                row["encoded_length"],
                row["decoded_bound"],
                b64_numbers(enc),
                b64_numbers(dec),
            ));
        }
    } else if let Some(rest) = name.strip_prefix("malformed-") {
        let index: u64 = rest.parse().unwrap();
        for row in fixture["malformed"].as_array().unwrap() {
            if row["config"].as_u64() == Some(index) {
                checks.push(format!(
                    "malformed (configuration {index}) {} {} {}",
                    b64_quoted(row["input"].as_str().unwrap()),
                    b64_quoted(row["decoded"].as_str().unwrap()),
                    b64_flag(row["error"].as_bool().unwrap()),
                ));
            }
        }
    } else if name == "strict" {
        for row in fixture["strict"].as_array().unwrap() {
            let encoding = if row["raw"].as_bool().unwrap() {
                "base64-raw-standard-encoding"
            } else {
                "base64-standard-encoding"
            };
            let input_hex = hex_encode_bytes(row["input"].as_str().unwrap().as_bytes());
            checks.push(format!(
                "malformed (base64-strict {encoding}) {} {} {}",
                b64_quoted(&input_hex),
                b64_quoted(row["decoded"].as_str().unwrap()),
                b64_flag(row["error"].as_bool().unwrap()),
            ));
        }
        checks.push("precise-errors ()".into());
        checks.push("configuration-errors ()".into());
        checks.push("text-conversion ()".into());
        for row in fixture["construct"].as_array().unwrap() {
            let input_str = row["input"].as_str().unwrap();
            let alphabet = hex_decode_bytes(input_str);
            let pattern = if alphabet.len() != 64 {
                format!("Base64AlphabetLength {}", alphabet.len())
            } else if row["reference_failure"]
                .as_str()
                .unwrap()
                .contains("newline")
            {
                let offset = alphabet.iter().position(|&v| v == 10 || v == 13).unwrap();
                format!("Base64AlphabetNewline {offset}")
            } else {
                let offset = alphabet
                    .iter()
                    .enumerate()
                    .position(|(i, v)| alphabet[..i].contains(v))
                    .unwrap();
                format!("Base64AlphabetDuplicate {offset}")
            };
            checks.push(format!(
                "(case base64-encoding (hex {}) of Err ({pattern}) -> True; other -> False)",
                b64_quoted(input_str)
            ));
        }
    } else if name == "buffers" {
        checks = vec!["buffers ()".into(), "aliases ()".into()];
    } else if name == "streams" {
        checks = vec![
            "writer-case ()".into(),
            "failed-write ()".into(),
            "reader-case ()".into(),
        ];
    } else if name == "long-stream" {
        checks = vec!["long-stream ()".into()];
    } else {
        panic!("unknown base64 case group: {name}");
    }
    let body = checks.join(",\n      ");
    format!(
        "{}\n{}\n  -- | Execute one complete independent fixture group under a single runtime identity.\n\
         \x20 main :: Unit ->{{IO r}} Int\n\
         \x20 main unit = with (io = newIO ()) in if all [\n      {body}\n    ] then 0 else 1\n",
        include_str!("fixtures/base64-encoding-consumer.cinch"),
        b64_configuration(&fixture),
    )
}

/// Compile the selected frontend explicitly and verify normal reclamation separately from poison quarantine.
fn run(name: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (module, source) in [
        (
            "Text.Base64.Encoding",
            include_str!("../prelude/Text/Base64/Encoding.cinch"),
        ),
        (
            "Effect.Base64",
            include_str!("../prelude/Effect/Base64.cinch"),
        ),
        (
            "Effect.Stream",
            include_str!("../prelude/Effect/Stream.cinch"),
        ),
        ("Text.Hex", include_str!("../prelude/Text/Hex.cinch")),
        (
            "Data.Bytes.Word",
            include_str!("../prelude/Data/Bytes/Word.cinch"),
        ),
    ] {
        std::fs::write(directory.path().join(format!("{module}.cinch")), source).unwrap();
    }
    std::fs::write(directory.path().join("Main.cinch"), case_source(name)).unwrap();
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
            .env("CINCH_HEAP_LIMIT", if debug { "256M" } else { "32M" })
            .env("CINCH_STACK_SIZE", "8M")
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{name} debug={debug}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
    }
}

/// Fixed standard/URL and raw configurations preserve all independent wires, length bounds and feed splits.
#[test]
fn base64_fixed_configurations_match_independent_wire_and_split_cases() {
    for index in 0..5 {
        run(&format!("valid-{index}"));
    }
}

/// Custom alphabets, including high bytes and NUL/255 padding, preserve every byte and independent result.
#[test]
fn base64_custom_configurations_match_independent_wire_and_split_cases() {
    for index in 5..9 {
        run(&format!("valid-{index}"));
    }
}

/// Malformed inputs retain exactly the independently recorded complete output prefix before failing.
#[test]
fn base64_malformed_inputs_preserve_independent_progress() {
    for index in 0..9 {
        run(&format!("malformed-{index}"));
    }
}

/// Strict unused-bit checks and constructor errors have precise module-owned diagnostics.
#[test]
fn base64_strict_bits_and_configuration_failures_are_precise() {
    run("strict");
}

/// Caller-buffer writes, shrinking overlap, returned tables and retained input never alias unexpectedly.
#[test]
fn base64_buffers_and_retained_states_are_independent() {
    run("buffers");
}

/// Odd short writes, sticky failures, delayed decoder errors and explicit finishing preserve continuations.
#[test]
fn base64_streams_finish_and_preserve_advanced_handles() {
    run("streams");
}

/// A 64 KiB input survives one-byte encoded source chunks under ordinary bounded memory.
#[test]
fn base64_one_byte_source_is_bounded_and_releases_storage() {
    run("long-stream");
}

/// New public and private declarations carry canonical module-owned documentation.
#[test]
fn base64_encoding_declarations_have_canonical_documentation() {
    for (name, source) in [
        (
            "Text.Base64.Encoding",
            include_str!("../prelude/Text/Base64/Encoding.cinch"),
        ),
        (
            "Effect.Base64",
            include_str!("../prelude/Effect/Base64.cinch"),
        ),
    ] {
        let parsed = cinch::cinchdoc::parse_source(source, Some(name), name, None, false).unwrap();
        assert!(parsed.doc.is_some());
        assert!(
            parsed.diagnostics.is_empty(),
            "{name}: {:?}",
            parsed.diagnostics
        );
        assert!(parsed.orphans.is_empty(), "{name}: {:?}", parsed.orphans);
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

/// The actual SIMD and custom-table Base64 paths compile on 32-bit and big-endian non-x86 targets.
/// This explicitly exercises Rust's target emitter and does not claim foreign execution.
#[test]
fn base64_encoding_kernels_compile_for_wasm_arm_and_big_endian_targets() {
    let directory = tempfile::tempdir().unwrap();
    for (triple, arch, endian) in [
        ("wasm32-unknown-unknown", "wasm32", "little"),
        ("aarch64-unknown-linux-gnu", "aarch64", "little"),
        ("powerpc64-unknown-linux-gnu", "powerpc64", "big"),
    ] {
        let profile = cinch::driver::target_profile(&cinch::driver::DriverOptions {
            target: Some(triple.into()),
            ..Default::default()
        })
        .unwrap_or_else(|_| {
            assert_eq!(arch, "powerpc64");
            let mut profile = cinch::core::TargetProfile::native();
            profile.triple = triple.into();
            profile.arch = arch.into();
            profile.endian = endian.into();
            profile
        });
        let project = directory.path().join(arch);
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            project.join("Text.Base64.Encoding.cinch"),
            include_str!("../prelude/Text/Base64/Encoding.cinch"),
        )
        .unwrap();
        std::fs::write(
            project.join("Main.cinch"),
            "-- | Reachable public Base64 fixed and custom codec paths for foreign targets.\nmodule Main where\n  import Text.Base64.Encoding\n  import Data.Bytes\n  import Data.Nat\n  import Data.Option\n  import Data.Result\n\n  -- | Exercise public 128-bit SIMD fixed encoding/decoding and custom table paths across targets.\n  main :: Int\n  main =\n    let input = bytes-new 48 in\n    let encoded = base64-encode-bytes base64-standard-encoding input in\n    let custom = (\n      case base64-encoding (base64-encoding-alphabet base64-url-encoding) of\n        Ok enc ->\n          case base64-decode-prefix enc (base64-encode-bytes enc input) of\n            (out, None) -> bytes-len out\n            (out, Some err) -> 0\n        Err err -> 0) in\n    case base64-decode-prefix base64-standard-encoding encoded of\n      (decoded, None) -> if bytes-len decoded == 48 && custom > 0 then 0 else 1\n      (decoded, Some err) -> 1\n",
        )
        .unwrap();
        let entry = project.join("Main.cinch");
        let path = project.join(format!("{arch}.ll"));
        let ir_path = path.clone();
        let ir = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                cinch::driver::driver_with_profile_opts(
                    cinch::driver::Mode::EmitIr,
                    cinch::check::StageMode::Refresh,
                    &entry,
                    Some(&ir_path),
                    &profile,
                    &cinch::driver::DriverOptions::default(),
                )
                .map(|_| std::fs::read_to_string(&ir_path).unwrap())
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        assert!(ir.contains("<16 x i8>") && ir.contains("bitcast <16 x i1>"));
        if endian == "big" {
            assert!(ir.contains("call i128 @llvm.bswap.i128"));
        }
        let output = std::process::Command::new(
            std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()),
        )
        .args(["-target", triple, "-O2", "-c", "-x", "ir"])
        .arg(&path)
        .arg("-o")
        .arg(path.with_extension("o"))
        .output()
        .unwrap();
        assert!(
            output.status.success(),
            "{triple}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
