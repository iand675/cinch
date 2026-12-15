//! JPEG decoding and encoding against the reference SDK (`tooling/jpeg_vectors.go`): files from an
//! independent encoder (`tooling/jpeg_inputs.py`: every common chroma layout, progressive and
//! restart-interval coding, grayscale, CMYK, YCCK and RGB-coded files) and the SDK's own test images
//! (4:1:1, 4:1:0 and 4:4:0 chroma, separate DC progressions, truncated progressive data) decode to
//! identical samples, RGB conversions and configurations; truncated and corrupted files fail as the
//! reference does; rasters of every pixel format and YCbCr planes of every chroma ratio encode to the
//! reference's exact bytes at qualities from 1 to 100. The kernels also lower for other targets.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("jpeg", &[
        ("image/jpeg.cinch", include_str!("../prelude/image/jpeg.cinch")),
        ("image/raster.cinch", include_str!("../prelude/image/raster.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// The fixture.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/jpeg-vectors.json")).unwrap()
}

/// A string field as a Cinch literal.
fn s(v: &Value, k: &str) -> String {
    format!("{:?}", v[k].as_str().unwrap())
}

/// The decoding rows as Cinch calls; the reference's end-of-data error is this codec's truncation error.
pub fn decode_rows() -> Vec<String> {
    fixture()["decode"].as_array().unwrap().iter().map(|r| {
        let err = r["error"].as_str().unwrap().replace("unexpected EOF", "unexpected end of JPEG data");
        let config = r["config"].as_str().unwrap().replace("unexpected EOF", "unexpected end of JPEG data");
        format!("decodes {} {:?} {} {} {} {} {} {} {:?}", s(r, "data"), err, s(r, "kind"), r["width"], r["height"], s(r, "ratio"), s(r, "planes"), s(r, "rgb"), config)
    }).collect()
}

/// The encoding rows as Cinch calls.
pub fn encode_rows() -> Vec<String> {
    fixture()["encode"].as_array().unwrap().iter().map(|r| {
        format!("encodes {} {} {} {} {} {} {} {} {}", s(r, "kind"), r["width"], r["height"], s(r, "pix"), s(r, "palette"), s(r, "ratio"), r["quality"], s(r, "digest"), r["length"])
    }).collect()
}

/// Every file decodes (or fails) exactly as the reference decoder.
#[test]
fn jpeg_decoding_matches_reference() {
    for batch in decode_rows().chunks(40) {
        run_batch(batch);
    }
}

/// Every raster and YCbCr image encodes to the reference encoder's bytes.
#[test]
fn jpeg_encoding_matches_reference() {
    for batch in encode_rows().chunks(30) {
        run_batch(batch);
    }
}

/// The kernels lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn jpeg_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Image.Jpeg", include_str!("../prelude/image/jpeg.cinch")),
            ("Image.Raster", include_str!("../prelude/image/raster.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import image/jpeg\nimport image/raster\n-- | Reach the kernels.\nmain: Int\nmain = case jpeg-encode 75 (raster-new Rgba8 9 9) of\n  Ok encoded -> (case jpeg-decode encoded of Ok m -> (if raster-width (jpeg-to-raster m) == 9 then 0 else 3); Err e -> 1)\n  Err e -> 2\n").unwrap();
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
        assert!(ir.contains("<4 x i32>") && ir.contains("<8 x i16>"));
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
fn jpeg_declarations_have_canonical_documentation() {
    common::assert_documented("Image.Jpeg", include_str!("../prelude/image/jpeg.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_jpeg", "helpers")
}
