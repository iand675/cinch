//! Independent SHA-224/SHA-256 states, persistent checkpoints and hashing streams.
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
        ("Text.Sha256", include_str!("../prelude/text/sha256.cinch")),
        (
            "Effect.Sha256",
            include_str!("../prelude/effect/sha256.cinch"),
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
    serde_json::from_str(include_str!("fixtures/sha256-state-vectors.json")).unwrap()
}

/// Whole-buffer variants, padding blocks, checkpoints and every requested split match independent bytes.
#[test]
fn sha256_variants_match_independent_digest_checkpoint_and_split_vectors() {
    let f = fixture();
    let checks = f["valid"]
        .as_array()
        .unwrap()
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
                "valid-case {} {} {} {:?} {:?} {} {:?} {:?} {:?} [{points}]",
                flag(row, "short"),
                row["size"],
                flag(row, "fill"),
                row["digest"].as_str().unwrap(),
                row["saved"].as_str().unwrap(),
                row["mid"],
                row["checkpoint"].as_str().unwrap(),
                row["append_sum"].as_str().unwrap(),
                row["append_saved"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(11) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Arbitrary chaining words, unused tail bytes and wrapping byte counts retain complete state semantics.
#[test]
fn sha256_restored_states_match_reference_canonicalization_and_wrapped_counts() {
    let f = fixture();
    let checks = f["arbitrary"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "arbitrary-case {} {} {:?} {:?} {:?} {:?} {:?}",
                flag(row, "short"),
                row["size"],
                row["state"].as_str().unwrap(),
                row["canonical"].as_str().unwrap(),
                row["before"].as_str().unwrap(),
                row["digest"].as_str().unwrap(),
                row["saved"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(20) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Both variants reject another identifier before checking the exact checkpoint size.
#[test]
fn sha256_checkpoint_errors_match_independent_variant_and_size_checks() {
    let f = fixture();
    let checks = f["loads"]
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
                "load-case {} {:?} {kind} {:?}",
                flag(row, "short"),
                row["input"].as_str().unwrap(),
                row["canonical"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(80) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Retained nonzero states, mutable inputs, digest outputs and checkpoint sources remain isolated.
#[test]
fn sha256_state_buffers_and_retained_branches_are_independent() {
    run("aliases False && aliases True && sha256-state-error-message InvalidSha256StateIdentifier == \"SHA-2 state identifier is invalid\" && sha256-state-error-message (InvalidSha256StateSize 108 107) == \"SHA-2 state requires 108 bytes; received 107\"");
}

/// Explicit and generic writes and bounded copies retain advanced source handles across errors.
#[test]
fn sha256_streams_preserve_digests_counts_and_source_continuations() {
    run("stream-cases False () && stream-cases True () && failed-copy () && invalid-copy () && zero-copy ()");
}

/// A full input delivered one byte at a time preserves bounded live memory and stack usage.
#[test]
fn sha256_single_byte_stream_copy_is_bounded_and_releases_buffers() {
    for short in [false, true] {
        run(&format!("case sha256-copy 1 (reader-from-bytes (bytes-new 65536)) (start {}) of (Ok count, (source, state)) -> count == 65536 && same (sha256-state-sum state) (sum {} (bytes-new 65536)); other -> False",if short{"True"}else{"False"},if short{"True"}else{"False"}));
    }
}

/// O2 must keep ephemeral input and padding owners live through the last private raw block read.
#[test]
fn rust_sha256_optimized_raw_buffer_owners_survive_calls_and_tail_loops() {
    let f = fixture();
    let digest = f["valid"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["short"] == false && row["size"] == 65536 && row["fill"] == false)
        .unwrap()["digest"]
        .as_str()
        .unwrap();
    run_with_optimization(
        &format!("lifetime 100 {:?} && aliases False && aliases True", digest),
        true,
    );
}

/// The SHA-256 SIMD schedule, rotate and byte-order kernels remain legal on 32-bit and non-x86 object targets.
/// This explicitly tests Rust's cross-target emitter, independently of selected host execution.
#[test]
fn sha256_kernels_compile_for_wasm_arm_and_big_endian_targets() {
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
        for (name, text) in [
            ("Text.Sha256", include_str!("../prelude/text/sha256.cinch")),
            ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(
            project.join("Main.cinch"),
            "import text/sha256\n-- | Reach the kernels.\nmain: Int\nmain = if bytes-len (sha256-sum (bytes-new 64)) == 32 then 0 else 1\n",
        )
        .unwrap();
        let ir_path = project.join("program.ll");
        let entry = project.join("Main.cinch");
        let ir = std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn(move || {
                cinch::driver::driver_with_profile_opts(
                    Mode::EmitIr,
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
        assert!(ir.contains("<4 x i32>") && ir.contains("call <4 x i32> @llvm.fshr.v4i32"));
        if endian == "big" {
            assert!(ir.contains("call i128 @llvm.bswap.i128"));
        }
        let output = std::process::Command::new(
            std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()),
        )
        .args(["-target", triple, "-O2", "-c", "-x", "ir"])
        .arg(project.join("program.ll"))
        .arg("-o")
        .arg(project.join("program.o"))
        .output()
        .unwrap();
        assert!(
            output.status.success(),
            "{triple}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// Render fixture booleans without relying on truthy integer coercion in the checked language.
fn flag(row: &Value, name: &str) -> &'static str {
    if row[name].as_bool().unwrap() {
        "True"
    } else {
        "False"
    }
}

/// New public and private declarations have canonical module-owned documentation.
#[test]
fn sha256_declarations_have_canonical_documentation() {
    for (name, source) in [
        ("Text.Sha256", include_str!("../prelude/text/sha256.cinch")),
        (
            "Effect.Sha256",
            include_str!("../prelude/effect/sha256.cinch"),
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
    common::cinch_corpus::source("lib_sha256", "helpers")
}
