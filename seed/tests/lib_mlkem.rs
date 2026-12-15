//! ML-KEM-768 and ML-KEM-1024 against vectors from a definition-level FIPS 203 reference
//! (`tooling/mlkem_vectors.py`) that the reference SDK confirmed (`tooling/mlkem_check.go`):
//! encapsulation keys derived from seeds, byte-exact encapsulation for explicit randomness,
//! decapsulation of those and of SDK-produced ciphertexts, implicit rejection of corrupted
//! ciphertexts, and rejection of malformed encapsulation keys. The kernels also lower for
//! other targets.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("mlkem", &[
        ("crypto/ml-kem.cinch", include_str!("../prelude/crypto/ml-kem.cinch")),
        ("crypto/constant-time.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
        ("text/sha3.cinch", include_str!("../prelude/text/sha3.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// The fixture.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/mlkem-vectors.json")).unwrap()
}

/// Seeds derive the reference keys; encapsulation, decapsulation and implicit rejection match.
#[test]
fn mlkem_matches_reference_keys_ciphertexts_and_shared_keys() {
    let f = fixture();
    let mut rows = f["rows"].as_array().unwrap().iter().map(|r| format!("full {} {:?} {:?} {:?} {:?} {:?} {:?} {:?}", r["size"], r["seed"].as_str().unwrap(), r["m"].as_str().unwrap(), r["ek"].as_str().unwrap(), r["c"].as_str().unwrap(), r["key"].as_str().unwrap(), r["bad"].as_str().unwrap(), r["rejected"].as_str().unwrap())).collect::<Vec<_>>();
    rows.extend(f["sdk"].as_array().unwrap().iter().map(|r| format!("decaps {} {:?} {:?} {:?}", r["size"], r["seed"].as_str().unwrap(), r["c"].as_str().unwrap(), r["key"].as_str().unwrap())));
    rows.extend(f["invalid"].as_array().unwrap().iter().map(|r| format!("invalid {:?}", r["ek"].as_str().unwrap())));
    rows.push("errors ()".to_string());
    for batch in rows.chunks(10) {
        run_batch(batch);
    }
}

/// The lane kernels lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn mlkem_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Crypto.MlKem", include_str!("../prelude/crypto/ml-kem.cinch")),
            ("Crypto.ConstantTime", include_str!("../prelude/crypto/constant-time.cinch")),
            ("Text.Sha3", include_str!("../prelude/text/sha3.cinch")),
            ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import crypto/ml-kem\n-- | Reach the kernels.\nmain: Int\nmain = case mlkem-decapsulation-key MlKem768 (bytes-new 64) of\n  Ok dk -> (case mlkem-encapsulation-key MlKem768 (mlkem-encapsulation-key-bytes (mlkem-encapsulation-key-of dk)) of Ok ek -> (case mlkem-encapsulate-with ek (bytes-new 32) of Ok r -> 0; Err e -> 1); Err e -> 3)\n  Err e -> 2\n").unwrap();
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
        assert!(ir.contains("<8 x i16>") && ir.contains("<4 x i32>"));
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
fn mlkem_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.MlKem", include_str!("../prelude/crypto/ml-kem.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_mlkem", "helpers")
}
