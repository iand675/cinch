//! DES, Triple DES and RC4 against the cryptography library (`tooling/des_rc4_vectors.py`):
//! known answers, ECB, CBC and CTR (including counter wrap) for 8- and 24-byte keys, and RC4
//! keystreams for keys of 1 to 256 bytes consumed in two calls, with replay from a retained
//! stream. The DES kernels also lower for other targets.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("des_rc4", &[
        ("crypto/des.cinch", include_str!("../prelude/crypto/des.cinch")),
        ("crypto/rc4.cinch", include_str!("../prelude/crypto/rc4.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// DES and Triple DES encrypt and decrypt every reference row in every mode.
#[test]
fn des_matches_reference_in_ecb_cbc_and_ctr() {
    let f: Value = serde_json::from_str(include_str!("fixtures/des-rc4-vectors.json")).unwrap();
    let mut rows = f["des"].as_array().unwrap().iter().map(|r| format!("des {:?} {:?} {:?} {:?} {:?}", r["mode"].as_str().unwrap(), r["key"].as_str().unwrap(), r["iv"].as_str().unwrap(), r["plain"].as_str().unwrap(), r["cipher"].as_str().unwrap())).collect::<Vec<_>>();
    rows.push("errors ()".to_string());
    run_batch(&rows);
}

/// RC4 keystreams match across split calls, and a retained stream replays.
#[test]
fn rc4_matches_reference_keystreams() {
    let f: Value = serde_json::from_str(include_str!("fixtures/des-rc4-vectors.json")).unwrap();
    let rows = f["rc4"].as_array().unwrap().iter().map(|r| format!("rc4 {:?} {:?} {:?} {}", r["key"].as_str().unwrap(), r["plain"].as_str().unwrap(), r["cipher"].as_str().unwrap(), r["split"])).collect::<Vec<_>>();
    run_batch(&rows);
}

/// The DES kernels lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn des_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Crypto.Des", include_str!("../prelude/crypto/des.cinch")),
            ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
            ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import crypto/des\n-- | Reach the kernels.\nmain: Int\nmain = case des-cipher (bytes-new 8) of\n  Ok c -> (case des-encrypt-block c (bytes-new 8) of Ok b -> 0; Err e -> 1)\n  Err e -> 2\n").unwrap();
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
        assert!(ir.contains("call i32 @llvm.fshr.i32") && ir.contains("call i32 @llvm.fshl.i32"));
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
fn des_rc4_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.Des", include_str!("../prelude/crypto/des.cinch"));
    common::assert_documented("Crypto.Rc4", include_str!("../prelude/crypto/rc4.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_des_rc4", "helpers")
}
