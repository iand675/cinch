//! PNG decoding against independent vectors from `tooling/png_vectors.py` (an encoder written from
//! the specification covering every color type, bit depth, filter, Adam7 interlacing and tRNS form,
//! plus files written by PIL), malformed-file rejection, and encode/decode round trips.
mod common;

use serde_json::Value;

/// Compile and run checks; the exit status is the first failing check, 200 if none.
fn run(checks: &[String]) {
    let dir = common::project("png", &[
        ("image/png.cinch", include_str!("../prelude/image/png.cinch")),
        ("image/raster.cinch", include_str!("../prelude/image/raster.cinch")),
        ("text/flate.cinch", include_str!("../prelude/text/flate.cinch")),
        ("text/zlib.cinch", include_str!("../prelude/text/zlib.cinch")),
        ("text/checksum.cinch", include_str!("../prelude/text/checksum.cinch")),
        ("text/adler32.cinch", include_str!("../prelude/text/adler32.cinch")),
        ("text/crc64.cinch", include_str!("../prelude/text/crc64.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every check.\n  main: Int\n  main = first [{}] 0\n", checks.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing check; 200 means every check passed");
    common::cleanup(&dir);
}

/// Every vector decodes to its expected raster and re-encodes losslessly.
#[test]
fn png_decodes_every_format_filter_and_interlace() {
    let f: Value = serde_json::from_str(include_str!("fixtures/png-vectors.json")).unwrap();
    let checks = f["vectors"].as_array().unwrap().iter()
        .map(|v| format!("png-case {:?} {} {} {} {:?} {:?}", v["png"].as_str().unwrap(), v["format"], v["width"], v["height"], v["pixels"].as_str().unwrap(), v["palette"].as_str().unwrap()))
        .collect::<Vec<_>>();
    for batch in checks.chunks(140) {
        run(batch);
    }
}

/// Malformed files are rejected.
#[test]
fn png_rejects_malformed_files() {
    let f: Value = serde_json::from_str(include_str!("fixtures/png-vectors.json")).unwrap();
    let checks = f["invalid"].as_array().unwrap().iter().map(|v| format!("rejected {:?}", v.as_str().unwrap())).collect::<Vec<_>>();
    run(&checks);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn png_declarations_have_canonical_documentation() {
    common::assert_documented("Image.Png", include_str!("../prelude/image/png.cinch"));
    common::assert_documented("Image.Raster", include_str!("../prelude/image/raster.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_png", "helpers")
}

/// The SIMD unfiltering kernels (including the big-endian Sub bodies) compile for AArch64,
/// WebAssembly and big-endian PowerPC; foreign execution is not claimed.
#[test]
fn png_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Image.Png", include_str!("../prelude/image/png.cinch")),
            ("Image.Raster", include_str!("../prelude/image/raster.cinch")),
            ("Text.Flate", include_str!("../prelude/text/flate.cinch")),
            ("Text.Zlib", include_str!("../prelude/text/zlib.cinch")),
            ("Text.Checksum", include_str!("../prelude/text/checksum.cinch")),
            ("Text.Adler32", include_str!("../prelude/text/adler32.cinch")),
            ("Text.Crc64", include_str!("../prelude/text/crc64.cinch")),
            ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import image/png\nimport image/raster\n-- | Reach the kernels.\nmain: Int\nmain = case png-decode (png-encode (raster-new Rgb8 9 3)) of\n  Ok r -> if raster-width r == 9 then 0 else 1\n  Err e -> 2\n").unwrap();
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
        assert!(ir.contains("<16 x i8>"));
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
