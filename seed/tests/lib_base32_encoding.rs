//! Configurable Base32 byte alphabets, strict progress, immutable states and stream adapters.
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
        ("Text.Base32", include_str!("../prelude/text/base32.cinch")),
        (
            "Effect.Base32",
            include_str!("../prelude/effect/base32.cinch"),
        ),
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
    std::fs::write(directory.path().join("Main.cinch"), format!("{HELPERS}\n  -- | Observe the complete runtime fixture result.\n  main: [IO r] Int\n  main = if ({body}) then 0 else 1\n", HELPERS = helpers_src())).unwrap();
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
        common::build_executable_with_profile(directory.path(), "Main.cinch", &exe, &profile)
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

/// Read independent alphabet/padding and byte-level reference results without an SDK at test time.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/base32-encoding-vectors.json")).unwrap()
}

/// Preserve arbitrary alphabet and padding bytes, including non-UTF-8 values and every short fringe.
#[test]
fn base32_configurable_bytes_match_independent_alphabets_padding_and_lengths() {
    let f = fixture();
    let checks = f["valid"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            format!(
                "valid-case {} {:?} {} {} {} {} {} {:?} {:?} {} {}",
                r["id"],
                r["alphabet"].as_str().unwrap(),
                if r["padding"] == -1 { "True" } else { "False" },
                r["padding"].as_i64().unwrap().max(0),
                r["size"],
                flag(r, "fill"),
                r["encoded_size"],
                r["encoded_hex"].as_str().unwrap(),
                r["encoded_sha256"].as_str().unwrap(),
                r["decoded_bound"],
                flag(r, "text_valid")
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(30) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Invalid bytes in every SIMD lane preserve exactly the preceding complete decoded quanta.
#[test]
fn base32_prefix_errors_match_independent_complete_quantum_progress() {
    let f = fixture();
    let checks = f["invalid"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            format!(
                "invalid-case {} {:?} {} {} {:?} {:?} {} {}",
                r["id"],
                r["alphabet"].as_str().unwrap(),
                if r["padding"] == -1 { "True" } else { "False" },
                r["padding"].as_i64().unwrap().max(0),
                r["input"].as_str().unwrap(),
                r["output"].as_str().unwrap(),
                r["position"],
                r["byte"]
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(72) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Alphabet construction and padding changes reject precise invalid values without mutating inputs.
#[test]
fn base32_configuration_errors_match_independent_validation_categories() {
    let f = fixture();
    let checks = f["config"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            format!(
                "configuration-case {:?} {} {} {:?}",
                r["alphabet"].as_str().unwrap(),
                if r["padding"] == -1 { "True" } else { "False" },
                r["padding"].as_i64().unwrap().max(0),
                r["kind"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    run(&format!("all [{}]", checks.join(",\n")));
}

/// Every split of representative fringes preserves encoder and decoder state without retained input aliases.
#[test]
fn base32_incremental_states_match_every_small_input_and_output_split() {
    let f = fixture();
    let sizes = [0, 1, 4, 5, 6, 9, 10, 17, 33, 65];
    let checks = f["valid"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["fill"] == false && sizes.contains(&r["size"].as_u64().unwrap()))
        .map(|r| {
            format!(
                "split-case {} {:?} {} {} {}",
                r["id"],
                r["alphabet"].as_str().unwrap(),
                if r["padding"] == -1 { "True" } else { "False" },
                r["padding"].as_i64().unwrap().max(0),
                r["size"]
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(30) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Fresh buffer, append and finite-destination APIs preserve prefixes, capacity checks and overlap safety.
#[test]
fn base32_buffers_and_persistent_branches_remain_independent() {
    run("buffer-cases && aliases && strict-cases");
}

/// Bounded stream adapters flush tails, retry short writes and delay sticky errors until output drains.
#[test]
fn base32_stream_adapters_preserve_tails_surplus_and_failures() {
    run("stream-cases ()");
}

/// One-byte decoder reads remain bounded under ordinary and poisoned-free memory validation.
#[test]
fn base32_small_stream_reads_release_buffers_and_preserve_every_byte() {
    run("small-reads ()");
}

/// An early CR/LF sends a large fixed-text suffix through bounded scalar collection and decoding.
#[test]
fn base32_wrapped_fixed_text_decoding_uses_bounded_stack() {
    run("let raw = corpus 65536 False in let encoded = base32-encode Base32Standard raw in case base32-decode Base32Standard (string-concat \"\\r\\n\" encoded) of Ok out -> same out raw; Err error -> False");
}

/// Optimized private table loads retain temporary configurations and input owners through the final use.
#[test]
fn rust_base32_optimized_custom_table_and_buffer_owners_survive_tail_loops() {
    run_with_optimization("owner-loop 100 && aliases && buffer-cases", true);
}

/// Every new declaration has canonical module-owned documentation.
#[test]
fn base32_all_declarations_have_canonical_documentation() {
    for (name, source) in [
        ("Text.Base32", include_str!("../prelude/text/base32.cinch")),
        (
            "Effect.Base32",
            include_str!("../prelude/effect/base32.cinch"),
        ),
    ] {
        let parsed = cinch::cinchdoc::parse_source(source, Some(name), name, None, false).unwrap();
        assert!(parsed.doc.is_some() && parsed.diagnostics.is_empty() && parsed.orphans.is_empty());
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
}

/// Actual 128-bit SIMD and custom-alphabet Base32 paths compile on 32-bit and non-x86 targets.
/// This explicitly tests the Rust emitter without claiming execution of foreign objects.
#[test]
fn base32_custom_kernels_compile_for_wasm_arm_and_big_endian_targets() {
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
            let mut p = cinch::core::TargetProfile::native();
            p.triple = triple.into();
            p.arch = arch.into();
            p.endian = endian.into();
            p
        });
        let project = directory.path().join(arch);
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            project.join("text/base32.cinch"),
            include_str!("../prelude/text/base32.cinch"),
        )
        .unwrap();
        std::fs::write(
            project.join("Main.cinch"),
            "-- | Reachable public Base32 fixed and custom codec paths for foreign targets.\nimport text/base32\nimport data/bytes\nimport data/nat\nimport data/option\nimport data/result\n\n-- | Exercise public 128-bit SIMD fixed encoding/decoding and custom table paths across targets.\nmain: Int\nmain =\n  let input = bytes-new 40 in\n  let encoded = base32-encode-bytes base32-standard-encoding input in\n  let custom = (\n    case base32-encoding (base32-encoding-alphabet base32-hex-encoding) of\n      Ok enc ->\n        case base32-decode-prefix enc (base32-encode-bytes enc input) of\n          (out, None) -> bytes-len out\n          (out, Some err) -> 0\n      Err err -> 0) in\n  case base32-decode-prefix base32-standard-encoding encoded of\n    (decoded, None) -> if bytes-len decoded == 40 && custom > 0 then 0 else 1\n    (decoded, Some err) -> 1\n",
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

/// Render independent fixture booleans with explicit language constructors.
fn flag(row: &Value, name: &str) -> &'static str {
    if row[name].as_bool().unwrap() {
        "True"
    } else {
        "False"
    }
}

/// Compact runtime consumers compare full bytes, independent digests, progress and persistent continuations.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_base32_encoding", "helpers")
}
