//! Immutable UUID values, complete independent observations and real serialized generation.
mod common;
use cinch::driver::Mode;
use sha2::{Digest, Sha256};

/// Retain every generated source and compiler artifact when qualification unwinds.
struct QualificationDirectory(Option<tempfile::TempDir>);

impl QualificationDirectory {
    /// Create one owned project that cleans up only after a successful qualification.
    fn new() -> Self {
        Self(Some(tempfile::tempdir().unwrap()))
    }

    /// Locate the project without transferring its cleanup responsibility.
    fn path(&self) -> &std::path::Path {
        self.0.as_ref().unwrap().path()
    }
}

impl Drop for QualificationDirectory {
    /// Preserve failing compiler, process and portable-object projects during unwinding.
    fn drop(&mut self) {
        if std::thread::panicking() {
            if let Some(directory) = self.0.take() {
                eprintln!(
                    "retained failed UUID qualification: {}",
                    directory.keep().display()
                );
            }
        }
    }
}

/// Select one explicitly requested source file or the byte-identical embedded baseline, recording exact bytes and provenance.
fn uuid_data_source(directory: &QualificationDirectory) -> String {
    let requested = std::env::var_os("CINCH_TEST_UUID_DATA_SOURCE").map(std::path::PathBuf::from);
    let (source, selected_path, mode) = match requested.as_ref() {
        Some(path) => {
            let selected = path.canonicalize().unwrap_or_else(|error| {
                let _ = std::fs::write(
                    directory.path().join("source-selection.error"),
                    format!("{}: {error}", path.display()),
                );
                panic!(
                    "explicit UUID source path {} could not be resolved: {error}",
                    path.display()
                );
            });
            let source = std::fs::read_to_string(&selected).unwrap_or_else(|error| {
                let _ = std::fs::write(
                    directory.path().join("source-selection.error"),
                    format!("{}: {error}", selected.display()),
                );
                panic!(
                    "explicit UUID source {} could not be read: {error}",
                    selected.display()
                );
            });
            (source, selected, "explicit-file")
        }
        None => (
            include_str!("../../experiments/uuid-candidate-v1/sources/Data.Uuid.cinch").to_owned(),
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .join("experiments/uuid-candidate-v1/sources/Data.Uuid.cinch"),
            "embedded-baseline",
        ),
    };
    let sha256 = format!("{:x}", Sha256::digest(source.as_bytes()));
    eprintln!(
        "UUID data source mode={mode} path={} sha256={sha256}",
        selected_path.display()
    );
    let selection = serde_json::json!({
        "module": "Data.Uuid", "mode": mode, "requested_path": requested,
        "selected_path": selected_path, "actual_source_sha256": sha256,
        "silent_fallback": false,
    });
    std::fs::write(directory.path().join("Data.Uuid.cinch"), source.as_bytes()).unwrap();
    std::fs::write(
        directory.path().join("uuid-source-selection.json"),
        serde_json::to_vec_pretty(&selection).unwrap(),
    )
    .unwrap();
    source
}

/// Compile actual candidate modules and execute normal and separately poisoned owner checks.
fn run(source: &str) {
    let directory = QualificationDirectory::new();
    let data_source = uuid_data_source(&directory);
    for (module, source) in [
        ("Data.Uuid", data_source.as_str()),
        (
            "Effect.Uuid",
            include_str!("../../experiments/uuid-candidate-v1/sources/Effect.Uuid.cinch"),
        ),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
        (
            "Data.Bytes.Word",
            include_str!("../prelude/data/bytes/word.cinch"),
        ),
        (
            "Effect.Random",
            include_str!("../prelude/effect/random.cinch"),
        ),
    ] {
        std::fs::write(directory.path().join(format!("{module}.cinch")), source).unwrap();
    }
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
    .unwrap_or_else(|error| {
        let _ = std::fs::write(
            directory.path().join("compiler.error"),
            format!("{error:?}"),
        );
        panic!("UUID compilation failed: {error:?}");
    });
    for poisoned in [false, true] {
        let output = std::process::Command::new(&executable)
            .env("CINCH_HEAP_LIMIT", if poisoned { "256M" } else { "32M" })
            .env("CINCH_STACK_SIZE", "8M")
            .env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_RC_DEBUG", if poisoned { "1" } else { "0" })
            .output()
            .unwrap();
        let label = if poisoned { "poison" } else { "normal" };
        std::fs::write(
            directory.path().join(format!("{label}.stdout")),
            &output.stdout,
        )
        .unwrap();
        std::fs::write(
            directory.path().join(format!("{label}.stderr")),
            &output.stderr,
        )
        .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "poisoned={poisoned}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr)
            .contains("cinch-leak: live=0 immortal=0 leaked=0"));
    }
}

fn quote_ascii_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if c.is_ascii() => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    out.push('"');
    out
}

fn uuid_bool(v: &serde_json::Value) -> &'static str {
    if v.as_bool().unwrap() { "True" } else { "False" }
}

fn render_uuid_cases(fixture: &serde_json::Value, mode: &str, start: usize, count: usize) -> String {
    let all_rows = fixture[mode].as_array().unwrap();
    let rows = if mode == "v7" {
        all_rows.as_slice()
    } else {
        let end = (start + count).min(all_rows.len());
        &all_rows[start..end]
    };
    assert!(!rows.is_empty());
    let mut values = Vec::with_capacity(rows.len());
    for row in rows {
        match mode {
            "parse" => values.push(format!(
                "ParseCase {} {} {} {} {}",
                quote_ascii_json(row["input_hex"].as_str().unwrap()),
                uuid_bool(&row["ok"]),
                quote_ascii_json(row["canonical"].as_str().unwrap()),
                quote_ascii_json(row["receiver"].as_str().unwrap()),
                uuid_bool(&row["must_panic"]),
            )),
            "compare" => values.push(format!(
                "CompareCase {} {} ({})",
                quote_ascii_json(row["first"].as_str().unwrap()),
                quote_ascii_json(row["second"].as_str().unwrap()),
                row["order"],
            )),
            "append" => values.push(format!(
                "AppendCase {} {} {}",
                quote_ascii_json(row["prefix"].as_str().unwrap()),
                quote_ascii_json(row["value"].as_str().unwrap()),
                quote_ascii_json(row["output"].as_str().unwrap()),
            )),
            "generated" => values.push(format!(
                "GeneratedCase {} {} {} {}",
                quote_ascii_json(row["algorithm"].as_str().unwrap()),
                quote_ascii_json(row["canonical"].as_str().unwrap()),
                row["version"],
                row["variant"],
            )),
            "v7" => values.push(format!(
                "ClockCase {} {} {} {}",
                row["unix_nanos"],
                row["repeat"],
                quote_ascii_json(row["entropy"].as_str().unwrap()),
                quote_ascii_json(row["canonical"].as_str().unwrap()),
            )),
            other => panic!("unknown UUID mode {other}"),
        }
    }
    let template = match mode {
        "parse" => include_str!("fixtures/uuid-parse.cinch.in"),
        "compare" => include_str!("fixtures/uuid-compare.cinch.in"),
        "append" => include_str!("fixtures/uuid-append.cinch.in"),
        "generated" => include_str!("fixtures/uuid-generated.cinch.in"),
        "v7" => include_str!("fixtures/uuid-v7.cinch.in"),
        other => panic!("unknown UUID mode {other}"),
    };
    assert_eq!(template.matches("@CASES@").count(), 1);
    template.replace("@CASES@", &format!("[{}]", values.join(",\n    ")))
}

/// Render committed public-operation vectors without requiring a reference SDK during CI.
#[test]
fn uuid_matches_all_independent_public_observations() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/uuid-vectors.json")).unwrap();
    for (mode, expected) in [
        ("parse", 660),
        ("append", 204),
        ("compare", 370),
        ("v7", 9),
        ("generated", 48),
    ] {
        let count = fixture[mode].as_array().unwrap().len();
        assert_eq!(count, expected);
        for start in (0..count).step_by(128) {
            run(&render_uuid_cases(&fixture, mode, start, 128));
        }
    }
}

/// Immutable buffers, trusted extraction and explicit clock range/exhaustion preserve values on refusal.
#[test]
fn uuid_preserves_ownership_and_checked_boundaries() {
    run(include_str!("fixtures/uuid-control.cinch"));
}

/// Actual system random and wall-clock providers feed the explicitly owned serialized generator.
#[test]
fn uuid_uses_real_entropy_clock_and_shared_generator_state() {
    run(include_str!("fixtures/uuid-io.cinch"));
}

/// Every public/private declaration, constructor, primitive and instance has canonical documentation.
#[test]
fn uuid_declarations_have_canonical_documentation() {
    let directory = QualificationDirectory::new();
    let data_source = uuid_data_source(&directory);
    for (module, source) in [
        ("Data.Uuid", data_source.as_str()),
        (
            "Effect.Uuid",
            include_str!("../../experiments/uuid-candidate-v1/sources/Effect.Uuid.cinch"),
        ),
    ] {
        let parsed =
            cinch::cinchdoc::parse_source(source, Some(module), module, None, false).unwrap();
        assert!(parsed.doc.is_some() && parsed.diagnostics.is_empty() && parsed.orphans.is_empty());
        let mut declarations = Vec::new();
        cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
        for declaration in declarations {
            let doc = declaration
                .doc
                .as_ref()
                .unwrap_or_else(|| panic!("{}", declaration.id));
            assert!(!doc.legacy);
            let text = doc.markdown.to_lowercase();
            assert!(!text.contains("golang") && !text.contains("go's") && !text.contains("go "));
        }
    }
}

/// Actual complete immutable adapters retain endian/vector/packed bodies and compile for32/64-bit and big-endian targets.
#[test]
fn uuid_full_adapters_compile_for_portable_targets() {
    for (triple, arch, endian) in [
        ("wasm32-unknown-unknown", "wasm32", "little"),
        ("aarch64-unknown-linux-gnu", "aarch64", "little"),
        ("powerpc64-unknown-linux-gnu", "powerpc64", "big"),
    ] {
        let directory = QualificationDirectory::new();
        let data_source = uuid_data_source(&directory);
        for (module, source) in [
            ("Data.Uuid", data_source.as_str()),
            ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
            (
                "Data.Bytes.Word",
                include_str!("../prelude/data/bytes/word.cinch"),
            ),
        ] {
            std::fs::write(directory.path().join(format!("{module}.cinch")), source).unwrap();
        }
        std::fs::write(
            directory.path().join("Main.cinch"),
            include_str!("fixtures/uuid-portable.cinch"),
        )
        .unwrap();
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
            profile.os = "linux".into();
            profile.word_size = 64;
            profile
        });
        let ir_path = directory.path().join("consumer.ll");
        common::drive_with_profile(
            Mode::EmitIr,
            cinch::check::StageMode::Refresh,
            directory.path(),
            "Main.cinch",
            Some(ir_path.clone()),
            &profile,
        )
        .unwrap_or_else(|error| {
            let _ = std::fs::write(
                directory.path().join("compiler.error"),
                format!("{error:?}"),
            );
            panic!("UUID portable emission failed for {triple}: {error:?}");
        });
        let ir = std::fs::read_to_string(&ir_path).unwrap();
        // LLVM permits the same quoted identifier to use literal or hexadecimal bytes.
        let has_define = |symbol: &str| {
            let escaped: String = symbol.bytes().map(|byte| format!("\\{byte:02X}")).collect();
            ir.lines().filter(|line| line.starts_with("define ")).any(|line| {
                line.contains(&format!("@\"{symbol}\"("))
                    || line.contains(&format!("@\"{escaped}\"("))
                    || line.contains(&format!("@{symbol}("))
            })
        };
        assert!(
            has_define("Data.Uuid.compare-packed") || has_define("Data.Uuid.uuid-compare"),
            "{triple}: missing UUID comparison definition"
        );
        for actual_body in ["@llvm.bswap.i64", "<16 x i8>", "icmp ult i64"] {
            assert!(
                ir.contains(actual_body),
                "{triple}: missing actual adapter body {actual_body}"
            );
        }
        let output = std::process::Command::new(
            std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()),
        )
        .args(["-target", triple, "-O2", "-c", "-x", "ir"])
        .arg(&ir_path)
        .arg("-o")
        .arg(directory.path().join("consumer.o"))
        .output()
        .unwrap();
        std::fs::write(directory.path().join("clang.stdout"), &output.stdout).unwrap();
        std::fs::write(directory.path().join("clang.stderr"), &output.stderr).unwrap();
        assert!(
            output.status.success(),
            "{triple}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
