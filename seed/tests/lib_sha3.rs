//! Independent SHA-3, SHAKE and cSHAKE digests, output streams, checkpoints and hashing streams.
//! Fixtures come from `tooling/sha3_state_vectors.py` (hashlib outputs, NIST SP 800-185
//! cSHAKE samples and a separate Python sponge model for checkpoints).
mod common;

use cinch::driver::Mode;
use serde_json::Value;

/// Execute real portable source with bounded live memory and separate poisoned-free validation.
fn run(body: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("Text.Sha3", include_str!("../prelude/text/sha3.cinch")),
        ("Effect.Sha3", include_str!("../prelude/effect/sha3.cinch")),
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
    serde_json::from_str(include_str!("fixtures/sha3-state-vectors.json")).unwrap()
}

/// Render a JSON array of naturals as a checked-language list.
fn list(value: &Value) -> String {
    format!("[{}]", value.as_array().unwrap().iter().map(Value::to_string).collect::<Vec<_>>().join(","))
}

/// Every variant, padding boundary, customization, checkpoint and requested split matches independent bytes.
#[test]
fn sha3_variants_match_independent_digest_checkpoint_and_split_vectors() {
    let f = fixture();
    let checks = f["valid"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "valid-case {} {:?} {:?} {} {:?} {:?} {} {:?} {}",
                row["variant"],
                row["name"].as_str().unwrap(),
                row["custom"].as_str().unwrap(),
                row["size"],
                row["digest"].as_str().unwrap(),
                row["saved"].as_str().unwrap(),
                row["mid"],
                row["checkpoint"].as_str().unwrap(),
                list(&row["splits"]),
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(34) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Successive reads of every size, including empty reads and block-crossing reads, concatenate to one stream.
#[test]
fn shake_readers_continue_one_output_stream_across_block_boundaries() {
    let f = fixture();
    let checks = f["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| format!("stream-reads {} {} {:?} {}", row["variant"], row["size"], row["output"].as_str().unwrap(), list(&row["reads"])))
        .collect::<Vec<_>>();
    run(&format!("all [{}]", checks.join(",\n")));
}

/// Identifier checks precede exact size, which precedes the pending-length check.
#[test]
fn sha3_checkpoint_errors_match_independent_identifier_size_and_tail_checks() {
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
                "tail" => 3,
                other => panic!("{other}"),
            };
            format!("load-case {} {:?} {kind}", row["variant"], row["input"].as_str().unwrap())
        })
        .collect::<Vec<_>>();
    run(&format!("all [{}]", checks.join(",\n")));
}

/// Retained branches, mutated caller buffers, sizes and error messages behave exactly.
#[test]
fn sha3_state_buffers_and_retained_branches_are_independent() {
    run("aliases () && sizes () && sha3-state-error-message InvalidSha3StateIdentifier == \"SHA-3 state identifier is invalid\" && sha3-state-error-message (InvalidSha3StateSize 573 5) == \"SHA-3 state requires 573 bytes; received 5\" && sha3-state-error-message (InvalidSha3StateTail 200) == \"SHA-3 state pending length is invalid: 200\"");
}

/// Explicit, generic and bounded-copy hashing agree; SHAKE readers adapt to the generic reader protocol.
#[test]
fn sha3_streams_preserve_digests_counts_and_source_continuations() {
    run("stream-case () && zero-copy () && reader-case ()");
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn sha3_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Sha3", include_str!("../prelude/text/sha3.cinch"));
    common::assert_documented("Effect.Sha3", include_str!("../prelude/effect/sha3.cinch"));
}

/// The Keccak-f[1600] permutation and sponge absorption kernels remain legal on 32-bit and non-x86 object targets.
#[test]
fn sha3_kernels_compile_for_wasm_arm_and_big_endian_targets() {
    let directory = tempfile::tempdir().unwrap();
    for (triple, arch, endian) in [
        ("wasm32-unknown-unknown", "wasm32", "little"),
        ("aarch64-unknown-linux-gnu", "aarch64", "little"),
        ("powerpc64-unknown-linux-gnu", "powerpc64", "big"),
    ] {
        let profile = cinch::driver::target_profile(&cinch::driver::DriverOptions { target: Some(triple.into()), ..Default::default() })
            .unwrap_or_else(|_| {
                let mut profile = cinch::core::TargetProfile::native();
                profile.triple = triple.into();
                profile.arch = arch.into();
                profile.endian = endian.into();
                profile
            });
        let project = directory.path().join(arch);
        std::fs::create_dir_all(&project).unwrap();
        for (name, text) in [
            ("Text.Sha3", include_str!("../prelude/text/sha3.cinch")),
            ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(
            project.join("Main.cinch"),
            "import text/sha3\n-- | Reach the kernels.\nmain: Int\nmain = if bytes-len (sha3-sum256 (bytes-new 136)) == 32 && bytes-len (shake128-sum (bytes-new 168) 64) == 64 then 0 else 1\n",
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
        assert!(ir.contains("call i64 @llvm.fshl.i64"));
        if endian == "big" {
            assert!(ir.contains("call i64 @llvm.bswap.i64"));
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

/// Checked consumers build input bytes from compact independent corpus descriptions.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_sha3", "helpers")
}
