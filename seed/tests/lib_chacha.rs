//! ChaCha20, Poly1305, ChaCha20-Poly1305 and XChaCha20-Poly1305 against independent implementations
//! (`tooling/chacha_vectors.py`: the cryptography library and libsodium): keystreams at every length
//! around block boundaries and counters near the 32-bit limit, including the RFC 8439 sample; Poly1305 tags
//! for random and carry-stressing keys and messages; seals that match byte for byte, open again, and refuse
//! tampered ciphertext, tags and additional data. The kernels also lower for other targets.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("chacha", &[
        ("crypto/chacha20-poly1305.cinch", include_str!("../prelude/crypto/chacha20-poly1305.cinch")),
        ("crypto/constant-time.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// The fixture.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/chacha-vectors.json")).unwrap()
}

/// A string field as a Cinch literal.
fn s(v: &Value, k: &str) -> String {
    format!("{:?}", v[k].as_str().unwrap())
}

/// Keystreams and Poly1305 tags match the references.
#[test]
fn chacha20_and_poly1305_match_reference() {
    let f = fixture();
    let mut rows = f["streams"].as_array().unwrap().iter().map(|r| format!("xors {} {} {} {} {}", s(r, "key"), s(r, "nonce"), r["counter"], s(r, "input"), s(r, "output"))).collect::<Vec<_>>();
    rows.extend(f["macs"].as_array().unwrap().iter().map(|r| format!("macs {} {} {}", s(r, "key"), s(r, "message"), s(r, "tag"))));
    for batch in rows.chunks(60) {
        run_batch(batch);
    }
}

/// Both AEADs seal byte for byte, open, and refuse tampering.
#[test]
fn chacha20poly1305_seals_match_reference_and_refuse_tampering() {
    let f = fixture();
    let mut rows = f["seals"].as_array().unwrap().iter().map(|r| format!("seals {} {} {} {} {}", s(r, "key"), s(r, "nonce"), s(r, "plaintext"), s(r, "aad"), s(r, "sealed"))).collect::<Vec<_>>();
    rows.extend(f["xseals"].as_array().unwrap().iter().map(|r| format!("xseals {} {} {} {} {}", s(r, "key"), s(r, "nonce"), s(r, "plaintext"), s(r, "aad"), s(r, "sealed"))));
    rows.push("refuses".into());
    run_batch(&rows);
}

/// The kernels lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn chacha_kernels_compile_for_arm_wasm_and_big_endian_targets() {
    let directory = tempfile::tempdir().unwrap();
    for (triple, arch, endian) in [
        ("aarch64-unknown-linux-gnu", "aarch64", "little"),
        ("wasm32-unknown-unknown", "wasm32", "little"),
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
            ("Crypto.ChaCha20Poly1305", include_str!("../prelude/crypto/chacha20-poly1305.cinch")),
            ("Crypto.ConstantTime", include_str!("../prelude/crypto/constant-time.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import crypto/chacha20-poly1305\n-- | Reach the kernels.\nmain: Int\nmain = case xchacha20poly1305-seal (bytes-new 32) (bytes-new 24) (bytes-new 70) (bytes-new 3) of\n  Ok sealed -> (case xchacha20poly1305-open (bytes-new 32) (bytes-new 24) sealed (bytes-new 3) of Ok p -> (if bytes-len p == 70 then 0 else 3); Err e -> 1)\n  Err e -> 2\n").unwrap();
        let ir_path = project.join("program.ll");
        let entry = project.join("Main.cinch");
        let ir = std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn(move || {
                cinch::driver::driver_with_profile_opts(cinch::driver::Mode::EmitIr, cinch::check::StageMode::Refresh, &entry, Some(&ir_path), &profile, &cinch::driver::DriverOptions::default())
                    .map(|_| std::fs::read_to_string(&ir_path).unwrap())
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        assert!(ir.contains("<4 x i32>") && ir.contains("mul i128"));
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
fn chacha_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.ChaCha20Poly1305", include_str!("../prelude/crypto/chacha20-poly1305.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_chacha", "helpers")
}
