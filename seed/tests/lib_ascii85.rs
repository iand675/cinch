//! Compiled ASCII85 consumers: independent vectors, all chunk splits and malformed input.
mod common;

use cinch::driver::Mode;
use serde_json::Value;

/// Build a consumer whose exit code identifies the first failed fixture.
fn run(name: &str, checks: Vec<String>) {
    let mut source = String::from(helpers_src());
    for (index, check) in checks.iter().enumerate() {
        source.push_str(&format!(
            "\n  step{index}: Int\n  step{index} = if ({check}) then step{} else {}\n",
            index + 1,
            index + 1
        ));
    }
    source.push_str(&format!(
        "\n  step{}: Int\n  step{} = 0\n  main: Int\n  main = step0\n",
        checks.len(),
        checks.len()
    ));
    execute(name, &source);
}

/// Compile actual modules and run with ownership validation, poisoning and a bounded heap.
fn execute(name: &str, source: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (module, source) in [
        (
            "Text.Ascii85",
            include_str!("../prelude/text/ascii85.cinch"),
        ),
        (
            "Effect.Ascii85",
            include_str!("../prelude/effect/ascii85.cinch"),
        ),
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
    .unwrap_or_else(|error| panic!("{name}: {error}"));
    let result = std::process::Command::new(&executable)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "32M")
        .output()
        .unwrap();
    let code = result.status.code().expect("normal termination");
    assert_eq!(
        code,
        0,
        "{name}: check {code}:\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stderr).contains("leaked=0"));
    let ir = std::fs::read_to_string(executable.with_extension("ll")).unwrap();
    assert!(
        ir.contains("<16 x i8>") && ir.contains("bitcast <16 x i1>"),
        "control-byte 128-bit SIMD classification missing"
    );
}

/// Runtime helpers keep split testing out of the compiler's constant-folding path.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_ascii85", "helpers")
}

/// Reference encodings and decoding errors also agree across every two-chunk boundary.
#[test]
fn ascii85_matches_independent_vectors_and_all_chunk_splits() {
    let vectors: Value =
        serde_json::from_str(include_str!("fixtures/go-stdlib-vectors.json")).unwrap();
    let mut checks = Vec::new();
    for row in vectors["buffers"].as_array().unwrap() {
        checks.push(format!(
            "vector {:?} {:?}",
            row["hex"].as_str().unwrap(),
            row["ascii85"].as_str().unwrap()
        ));
    }
    for row in vectors["ascii85_decodes"].as_array().unwrap() {
        let offset = row["error_offset"].as_str().unwrap();
        checks.push(format!(
            "decode-vector {:?} {:?} {} {}",
            row["encoded_hex"].as_str().unwrap(),
            row["decoded_hex"].as_str().unwrap(),
            if offset.is_empty() { "True" } else { "False" },
            if offset.is_empty() { "0" } else { offset }
        ));
    }
    checks.extend([
        "vector \"00\" \"!!\"".into(),
        "vector \"0000\" \"!!!\"".into(),
        "vector \"000000\" \"!!!!\"".into(),
        "vector \"00000000\" \"z\"".into(),
        "vector \"0000000000\" \"z!!\"".into(),
        "vector \"0000000000000000\" \"zz\"".into(),
        "ascii85-max-encoded-length 0 == 0 && ascii85-max-encoded-length 1 == 5 && ascii85-max-encoded-length 5 == 10".into(),
    ]);
    run("ascii85-vectors-and-splits", checks);
}

/// Every declaration, including private kernels and continuation constructors, has canonical docs.
#[test]
fn ascii85_declarations_have_canonical_documentation() {
    for (module, source) in [
        (
            "Text.Ascii85",
            include_str!("../prelude/text/ascii85.cinch"),
        ),
        (
            "Effect.Ascii85",
            include_str!("../prelude/effect/ascii85.cinch"),
        ),
    ] {
        let parsed =
            cinch::cinchdoc::parse_source(source, Some(module), module, None, false).unwrap();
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
            assert!(
                !text.contains("golang") && !text.contains("go's") && !text.contains("go "),
                "{}",
                declaration.id
            );
        }
    }
}

/// Actual ASCII85 SIMD control-skipping and codec paths compile on wasm32, ARM and big-endian PowerPC.
#[test]
fn ascii85_simd_kernels_compile_for_arm_and_big_endian() {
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
            project.join("text/ascii85.cinch"),
            include_str!("../prelude/text/ascii85.cinch"),
        )
        .unwrap();
        std::fs::write(
            project.join("Main.cinch"),
            "-- | Reachable public ASCII85 encode, decode and buffer paths for foreign targets.\nimport text/ascii85\nimport data/bytes\nimport data/nat\nimport data/option\nimport data/result\n\n-- | Exercise public ASCII85 encoding, 128-bit SIMD control skipping and overlap decoding across targets.\nmain: Int\nmain =\n  let input = bytes-new 32 in\n  let encoded = ascii85-encode-bytes input in\n  let scratch = bytes-new 64 in\n  case ascii85-decode-bytes encoded of\n    Err err -> 1\n    Ok decoded -> case ascii85-decode-into scratch 0 encoded True of\n      Ok (written, used, None) -> if bytes-len decoded == 32 && written == 32 && used == bytes-len encoded then 0 else 1\n      other -> 1\n",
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

/// Both frontends prefer native-endian bodies independently of fallback order.
/// The target byte-order observation itself uses only safe vector instructions.
#[test]
fn native_endian_alternatives_precede_defaults_in_either_order() {
    let source = common::cinch_corpus::source("lib_ascii85", "native_endian_alternatives_precede_defaults_in_either_order");
    assert_eq!(common::source_frontend::run_source(source).unwrap(), 0);
}

/// Explicit trust cannot conceal visible memory effects from a declared pure row.
#[test]
fn inline_containment_still_rejects_visible_effects_in_pure_rows() {
    for body in [
        "llvm {\n      %pointer = inttoptr i64 %0 to ptr\n      %word = load volatile i64, ptr %pointer, align 1\n      ret i64 %word\n    }",
        "unsafe llvm {\n      %pointer = inttoptr i64 %0 to ptr\n      %word = load volatile i64, ptr %pointer, align 1\n      ret i64 %word\n    }",
        "unsafe llvm {\n      %pointer = inttoptr i64 %0 to ptr\n      store i64 0, ptr %pointer, align 1\n      ret i64 %0\n    }",
    ] {
        let source = format!("prim invalid: I64 -> I64\n  {body}\nmain: Int\nmain = 0\n");
        let error = common::source_frontend::check_sources(&source, "containment.cinch").unwrap_err();
        assert!(error.contains("containment"), "{error}");
    }
}

/// Stream adapters preserve partial words, short writes, pending output snapshots,
/// original error offsets and terminal failure state under ownership validation.
#[test]
fn ascii85_stream_adapters_preserve_chunk_and_failure_contracts() {
    let mut source = helpers_src().replace(
        "  import text/hex\n",
        "  import text/hex\n  import effect/ascii85\n  import effect/stream\n",
    );
    source.push_str(common::cinch_corpus::source("lib_ascii85", "ascii85_stream_adapters_preserve_chunk_and_failure_contracts"));
    execute("ascii85-stream-contracts", &source);
}
