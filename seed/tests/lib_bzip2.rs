//! Bzip2 decompression against libbzip2 encodings from `tooling/bzip2_vectors.py`: six corpus
//! shapes (including long runs and a geometric distribution that forces long Huffman codes),
//! block sizes 1, 5 and 9, multi-block and multi-stream inputs, and the empty stream. Decoded
//! output is compared by SHA-256 digest and length. Malformed inputs report precise errors.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("bzip2", &[
        ("text/bzip2.cinch", include_str!("../prelude/text/bzip2.cinch")),
        ("text/sha256.cinch", include_str!("../prelude/text/sha256.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// Every libbzip2 encoding decodes to its corpus.
#[test]
fn bzip2_decodes_reference_streams() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/bzip2-vectors.json")).unwrap();
    let checks = fixture["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| format!("decodes {} {} {:?} {:?}", row["kind"], row["size"], row["packed"].as_str().unwrap(), row["digest"].as_str().unwrap()))
        .collect::<Vec<_>>();
    for batch in checks.chunks(25) {
        run_batch(batch);
    }
}

/// Malformed headers, truncations, corrupted CRCs, randomized blocks and trailing bytes are rejected.
#[test]
fn bzip2_rejects_malformed_streams() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/bzip2-vectors.json")).unwrap();
    let mut checks = fixture["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| format!("rejects {:?} {:?}", row["packed"].as_str().unwrap(), row["error"].as_str().unwrap()))
        .collect::<Vec<_>>();
    checks.push("messages ()".to_string());
    run_batch(&checks);
}

/// The bit-window and CRC kernels lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn bzip2_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Text.Bzip2", include_str!("../prelude/text/bzip2.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import text/bzip2\nimport data/bytes/build\n-- | Reach the kernels.\nmain: Int\nmain = case bzip2-decompress (bytes-from-u8s [66, 90, 104, 57, 23, 114, 69, 56, 80, 144, 0, 0, 0, 0]) of\n  Ok out -> if bytes-len out == 0 then 0 else 1\n  Err e -> 2\n").unwrap();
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
        assert!(ir.contains("@llvm.bswap.i64") && ir.contains("@llvm.bswap.i32"));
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
fn bzip2_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Bzip2", include_str!("../prelude/text/bzip2.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_bzip2", "helpers")
}
