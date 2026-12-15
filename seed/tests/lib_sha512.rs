//! Independent SHA-384/SHA-512/SHA-512/t digests, persistent checkpoints and hashing streams.
//! Fixtures come from `tooling/sha512_state_vectors.py` (hashlib digests and a
//! separate Python compression model for checkpoint bytes).
mod common;

use cinch::driver::Mode;
use serde_json::Value;

/// Execute real portable source with bounded live memory and separate poisoned-free validation.
fn run(body: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("Text.Sha512", include_str!("../prelude/text/sha512.cinch")),
        ("Effect.Sha512", include_str!("../prelude/effect/sha512.cinch")),
        ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
        ("Effect.Stream", include_str!("../prelude/effect/stream.cinch")),
        ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
    ] {
        std::fs::write(directory.path().join(format!("{name}.cinch")), source).unwrap();
    }
    std::fs::write(
        directory.path().join("Main.cinch"),
        format!("{HELPERS}\n  -- | Observe the complete runtime fixture result.\n  main: [IO r] Int\n  main = if ({body}) then 0 else 1\n", HELPERS = helpers_src()),
    )
    .unwrap();
    let exe = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile { reclaim: true, rc_debug: true, ..cinch::core::TargetProfile::native() };
    common::drive_with_profile(Mode::Build, cinch::check::StageMode::Refresh, directory.path(), "Main.cinch", Some(exe.clone()), &profile).unwrap();
    for debug in [false, true] {
        let output = std::process::Command::new(&exe)
            .env("CINCH_RC_DEBUG", if debug { "1" } else { "0" })
            .env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_STACK_SIZE", "8M")
            .env("CINCH_HEAP_LIMIT", if debug { "256M" } else { "32M" })
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "debug={debug}: {}", String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
    }
}

/// Read fixed independent results without requiring any reference toolchain during tests.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/sha512-state-vectors.json")).unwrap()
}

/// Render fixture booleans as checked-language constructors.
fn flag(row: &Value, name: &str) -> &'static str {
    if row[name].as_bool().unwrap() { "True" } else { "False" }
}

/// Whole-buffer variants, padding boundaries, checkpoints and every requested split match independent bytes.
#[test]
fn sha512_variants_match_independent_digest_checkpoint_and_split_vectors() {
    let f = fixture();
    let checks = f["valid"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let points = row["splits"].as_array().unwrap().iter().map(Value::to_string).collect::<Vec<_>>().join(",");
            format!(
                "valid-case {} {} {} {:?} {:?} {} {:?} [{points}]",
                row["variant"],
                row["size"],
                flag(row, "fill"),
                row["digest"].as_str().unwrap(),
                row["saved"].as_str().unwrap(),
                row["mid"],
                row["checkpoint"].as_str().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(19) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Every variant rejects another identifier before checking the exact checkpoint size.
#[test]
fn sha512_checkpoint_errors_match_independent_variant_and_size_checks() {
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
            format!("load-case {} {:?} {kind}", row["variant"], row["input"].as_str().unwrap())
        })
        .collect::<Vec<_>>();
    run(&format!("all [{}]", checks.join(",\n")));
}

/// Retained states, mutable inputs, digest outputs and error messages remain isolated and exact.
#[test]
fn sha512_state_buffers_and_retained_branches_are_independent() {
    run("aliases 7 && aliases 4 && aliases 5 && sha512-state-error-message InvalidSha512StateIdentifier == \"SHA-512 state identifier is invalid\" && sha512-state-error-message (InvalidSha512StateSize 204 203) == \"SHA-512 state requires 204 bytes; received 203\"");
}

/// Explicit and generic writes and bounded copies retain advanced source handles and reject zero chunks.
#[test]
fn sha512_streams_preserve_digests_counts_and_source_continuations() {
    run("stream-case 7 && stream-case 6 && zero-copy ()");
}

/// The SHA-512 SIMD schedule, rotate and byte-order kernels remain legal on 32-bit and non-x86 object targets.
#[test]
fn sha512_kernels_compile_for_wasm_arm_and_big_endian_targets() {
    let directory = tempfile::tempdir().unwrap();
    for (triple, arch, endian) in [
        ("wasm32-unknown-unknown", "wasm32", "little"),
        ("aarch64-unknown-linux-gnu", "aarch64", "little"),
        ("powerpc64-unknown-linux-gnu", "powerpc64", "big"),
    ] {
        let profile = cinch::driver::target_profile(&cinch::driver::DriverOptions { target: Some(triple.into()), ..Default::default() })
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
            ("Text.Sha512", include_str!("../prelude/text/sha512.cinch")),
            ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(
            project.join("Main.cinch"),
            "import text/sha512\n-- | Reach the kernels.\nmain: Int\nmain = if bytes-len (sha512-sum (bytes-new 128)) == 64 then 0 else 1\n",
        )
        .unwrap();
        let ir_path = project.join("program.ll");
        let entry = project.join("Main.cinch");
        let ir = std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn(move || {
                cinch::driver::driver_with_profile_opts(Mode::EmitIr, cinch::check::StageMode::Refresh, &entry, Some(&ir_path), &profile, &cinch::driver::DriverOptions::default())
                    .map(|_| std::fs::read_to_string(&ir_path).unwrap())
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        assert!(ir.contains("<2 x i64>") && ir.contains("call <2 x i64> @llvm.fshr.v2i64"));
        if endian == "big" {
            assert!(ir.contains("call i128 @llvm.bswap.i128"));
        }
        let output = std::process::Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
            .args(["-target", triple, "-O2", "-c", "-x", "ir"])
            .arg(project.join("program.ll"))
            .arg("-o")
            .arg(project.join("program.o"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{triple}: {}", String::from_utf8_lossy(&output.stderr));
    }
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn sha512_declarations_have_canonical_documentation() {
    for (name, source) in [
        ("Text.Sha512", include_str!("../prelude/text/sha512.cinch")),
        ("Effect.Sha512", include_str!("../prelude/effect/sha512.cinch")),
    ] {
        common::assert_documented(name, source);
    }
}

/// Checked consumers build input bytes from compact independent corpus descriptions.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_sha512", "helpers")
}
