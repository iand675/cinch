//! GIF decoding and encoding against the reference SDK (`tooling/gif_vectors.go`): animations
//! with global and local palettes, transparency, sub-rectangle frames, delays, disposal methods
//! and every loop mode are encoded byte for byte as the reference encoder writes them and decoded
//! to the reference frames; interlaced and GIF87a files written by PIL decode to the reference
//! frames; malformed files fail with the reference error kind.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("gif", &[
        ("image/gif.cinch", include_str!("../prelude/image/gif.cinch")),
        ("image/raster.cinch", include_str!("../prelude/image/raster.cinch")),
        ("text/lzw.cinch", include_str!("../prelude/text/lzw.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// A Cinch description of an animation: screen, loop, background, global palette and frames.
fn animation(g: &Value) -> String {
    let frames = g["frames"].as_array().unwrap().iter().map(|f| {
        format!("(Spec {} {} {} {} \"{}\" \"{}\" {} {})", f["left"], f["top"], f["width"], f["height"], f["pix"].as_str().unwrap(), f["palette"].as_str().unwrap(), f["delay"], f["disposal"])
    }).collect::<Vec<_>>();
    format!("(Want {} {} ({}) {} \"{}\" [{}])", g["width"], g["height"], g["loop"], g["background"], g["global"].as_str().unwrap(), frames.join(", "))
}

/// The fixture.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/gif-vectors.json")).unwrap()
}

/// Every animation encodes to exactly the reference bytes.
#[test]
fn gif_encodes_reference_bytes() {
    let f = fixture();
    let rows = f["encode"].as_array().unwrap().iter().map(|r| format!("encodes {} \"{}\"", animation(&r["gif"]), r["bytes"].as_str().unwrap())).collect::<Vec<_>>();
    for batch in rows.chunks(12) {
        run_batch(batch);
    }
}

/// Every file decodes to the reference frames or fails with the reference kind.
#[test]
fn gif_decodes_reference_frames_and_errors() {
    let f = fixture();
    let mut rows = f["decode"].as_array().unwrap().iter().map(|r| {
        if r["error"].as_str().unwrap().is_empty() {
            format!("decodes \"{}\" {}", r["bytes"].as_str().unwrap(), animation(&r["gif"]))
        } else {
            format!("rejects \"{}\" {:?}", r["bytes"].as_str().unwrap(), r["error"].as_str().unwrap())
        }
    }).collect::<Vec<_>>();
    rows.push("single ()".to_string());
    for batch in rows.chunks(14) {
        run_batch(batch);
    }
}

/// The index validator lowers for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn gif_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Image.Gif", include_str!("../prelude/image/gif.cinch")),
            ("Image.Raster", include_str!("../prelude/image/raster.cinch")),
            ("Text.Lzw", include_str!("../prelude/text/lzw.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import image/gif\nimport image/raster\n-- | Reach the kernels.\nmain: Int\nmain = case gif-decode (bytes-new 3) of\n  Ok r -> 0\n  Err e -> 1\n").unwrap();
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
        assert!(ir.contains("icmp ult <16 x i8>") && ir.contains("bitcast <16 x i1>"));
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
fn gif_declarations_have_canonical_documentation() {
    common::assert_documented("Image.Gif", include_str!("../prelude/image/gif.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_gif", "helpers")
}
