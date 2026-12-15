//! AES block encryption on hardware and constant-time portable paths, keystream modes,
//! CBC and GCM against independent vectors from `tooling/aes_vectors.py` (OpenSSL through
//! the Python cryptography package, plus FIPS-197 and SP 800-38D known answers).
mod common;

use cinch::driver::Mode;
use serde_json::Value;

/// Execute real portable source with bounded live memory and separate poisoned-free validation.
fn run(body: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("Crypto.Aes", include_str!("../prelude/crypto/aes.cinch")),
        ("Crypto.Cipher", include_str!("../prelude/crypto/cipher.cinch")),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
        ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
    ] {
        std::fs::write(directory.path().join(format!("{name}.cinch")), source).unwrap();
    }
    std::fs::write(
        directory.path().join("Main.cinch"),
        format!("{HELPERS}\n  -- | Observe the complete runtime fixture result.\n  main: Int\n  main = if ({body}) then 0 else 1\n", HELPERS = helpers_src()),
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

/// Read fixed independent results without requiring any reference library during tests.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/aes-vectors.json")).unwrap()
}

/// FIPS-197 and independent single-block vectors match on both the hardware and portable paths.
#[test]
fn aes_blocks_match_fips_and_independent_vectors_on_both_paths() {
    let f = fixture();
    let checks = f["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| format!("block-case {:?} {:?} {:?}", row["key"].as_str().unwrap(), row["plain"].as_str().unwrap(), row["cipher"].as_str().unwrap()))
        .collect::<Vec<_>>();
    run(&format!("all [{}] && hardware-selected ()", checks.join(",\n")));
}

/// CTR, OFB, CFB and CBC match one-shot vectors, and chunked streams equal one-shot output at every split.
#[test]
fn keystream_and_cbc_modes_match_vectors_and_resume_across_splits() {
    let f = fixture();
    let checks = f["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let splits = format!("[{}]", row["splits"].as_array().unwrap().iter().map(Value::to_string).collect::<Vec<_>>().join(","));
            format!(
                "stream-case {:?} {:?} {} {:?} {:?} {:?} {:?} {splits}",
                row["key"].as_str().unwrap(),
                row["iv"].as_str().unwrap(),
                row["size"],
                row["ctr"].as_str().unwrap(),
                row["ofb"].as_str().unwrap(),
                row["cfb"].as_str().unwrap(),
                row.get("cbc").and_then(Value::as_str).unwrap_or(""),
            )
        })
        .collect::<Vec<_>>();
    let wrap = &f["wrap"];
    run(&format!(
        "all [{}] && wrap-case {:?} {:?} {:?}",
        checks.join(",\n"),
        wrap["key"].as_str().unwrap(),
        wrap["iv"].as_str().unwrap(),
        wrap["ctr"].as_str().unwrap()
    ));
}

/// GCM seals and opens every tag size, nonce size and AAD shape, and rejects every tampered input.
#[test]
fn gcm_matches_vectors_and_rejects_tampering_on_both_paths() {
    let f = fixture();
    let checks = f["gcm"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "gcm-case {:?} {:?} {} {:?} {} {:?}",
                row["key"].as_str().unwrap(),
                row["nonce"].as_str().unwrap(),
                row["size"],
                row["aad"].as_str().unwrap(),
                row["tag"],
                row["sealed"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(20) {
        run(&format!("all [{}]", batch.join(",\n")));
    }
}

/// Every misuse is reported with its precise error before any output is produced.
#[test]
fn cipher_errors_are_precise_and_rendered() {
    run("errors ()");
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn aes_and_cipher_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.Aes", include_str!("../prelude/crypto/aes.cinch"));
    common::assert_documented("Crypto.Cipher", include_str!("../prelude/crypto/cipher.cinch"));
}

/// The portable lanes, AES-NI, ARMv8 AES (with ArmAes evidence), PCLMULQDQ and detection bodies
/// all assemble for their targets; foreign execution is not claimed.
#[test]
fn aes_kernels_compile_for_x86_arm_wasm_and_big_endian_targets() {
    let directory = tempfile::tempdir().unwrap();
    let mut source = String::from("import crypto/aes\nimport crypto/cipher\nimport data/wide\n-- | Reach every kernel.\nmain: Int\nmain = case aes-key (bytes-new 32) of\n  Ok key -> let c = aes-cipher key in case gcm-seal (gcm c) (bytes-new 12) (bytes-new 40) (bytes-new 3) of\n    Ok sealed -> if bytes-len sealed == 56 && eq-u128 (aes-decrypt-word key (aes-encrypt-word key 7)) 7 then 0 else 1\n    Err e -> 2\n  Err e -> 3\n");
    source.push('\n');
    for (triple, arch, endian, features) in [
        ("x86_64-unknown-linux-gnu", "x86_64", "little", vec![]),
        ("aarch64-unknown-linux-gnu", "aarch64", "little", vec!["ArmAes"]),
        ("aarch64-unknown-linux-gnu", "aarch64", "little", vec![]),
        ("wasm32-unknown-unknown", "wasm32", "little", vec![]),
        ("powerpc64-unknown-linux-gnu", "powerpc64", "big", vec![]),
    ] {
        let mut profile = cinch::driver::target_profile(&cinch::driver::DriverOptions { target: Some(triple.into()), ..Default::default() })
            .unwrap_or_else(|_| {
                let mut profile = cinch::core::TargetProfile::native();
                profile.triple = triple.into();
                profile.arch = arch.into();
                profile.endian = endian.into();
                profile
            });
        for feature in &features {
            profile.features.push((*feature).into());
        }
        let project = directory.path().join(format!("{arch}-{}", features.len()));
        std::fs::create_dir_all(&project).unwrap();
        for (name, text) in [
            ("Crypto.Aes", include_str!("../prelude/crypto/aes.cinch")),
            ("Crypto.Cipher", include_str!("../prelude/crypto/cipher.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), &source).unwrap();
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
        assert!(ir.contains("<16 x i8>"));
        if arch == "x86_64" {
            assert!(ir.contains("aesenc") && ir.contains("pclmulqdq"));
        }
        if !features.is_empty() {
            assert!(ir.contains("aese") && ir.contains("aesmc"));
        }
        let output = std::process::Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
            .args(["-target", triple, "-O2", "-c", "-x", "ir"])
            .arg(project.join("program.ll"))
            .arg("-o")
            .arg(project.join("program.o"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{triple} {features:?}: {}", String::from_utf8_lossy(&output.stderr));
    }
}

/// Checked consumers that decode compact fixture rows.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_aes", "helpers")
}
