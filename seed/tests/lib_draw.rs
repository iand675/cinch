//! Compositing against the reference SDK's draw package (`tooling/draw_vectors.go`): Src and
//! Over, with and without masks and with uniform sources, over clipped rectangles, for 8- and
//! 16-bit RGBA, 8- and 16-bit gray and indexed destinations and sources, and Floyd-Steinberg
//! dithering onto indexed rasters. Every destination pixel must match.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("draw", &[
        ("image/draw.cinch", include_str!("../prelude/image/draw.cinch")),
        ("image/raster.cinch", include_str!("../prelude/image/raster.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// A Cinch raster description.
fn image(v: &Value) -> String {
    format!("(Img {:?} {} {} \"{}\" \"{}\")", v["kind"].as_str().unwrap(), v["width"], v["height"], v["pix"].as_str().unwrap(), v["palette"].as_str().unwrap())
}

/// A signed integer literal.
fn int(v: &Value) -> String {
    format!("({})", v.as_i64().unwrap())
}

/// Every reference draw produces the reference destination pixels.
#[test]
fn draw_matches_reference_compositing() {
    let rows: Value = serde_json::from_str(include_str!("fixtures/draw-vectors.json")).unwrap();
    let checks = rows.as_array().unwrap().iter().map(|r| {
        let rect = r["rect"].as_array().unwrap().iter().map(int).collect::<Vec<_>>().join(" ");
        let pt = |k: &str| format!("({}, {})", int(&r[k][0]), int(&r[k][1]));
        let mask = if r["mask"].is_null() { "None".to_string() } else { format!("(Some {})", image(&r["mask"])) };
        let uniform = if r["uniform"].is_null() { "None".to_string() } else { let u = r["uniform"].as_array().unwrap(); format!("(Some ({}, {}, {}, {}))", u[0], u[1], u[2], u[3]) };
        format!("row {} {} {} {} {} {} {} {:?} {} \"{}\"", image(&r["dst"]), image(&r["src"]), mask, uniform, rect, pt("sp"), pt("mp"), r["op"].as_str().unwrap(), if r["dither"].as_bool().unwrap() { "True" } else { "False" }, r["out"].as_str().unwrap())
    }).collect::<Vec<_>>();
    for batch in checks.chunks(22) {
        run_batch(batch);
    }
}

/// The four-pixel compositing kernels lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn draw_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Image.Draw", include_str!("../prelude/image/draw.cinch")),
            ("Image.Raster", include_str!("../prelude/image/raster.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import image/draw\nimport image/raster\n-- | Reach the kernels.\nmain: Int\nmain = let d = raster-new Rgba8 8 2 in if bytes-len (raster-pixels (draw (draw d (draw-rect 0 0 8 2) d (0, 0) DrawOver) (draw-rect 0 0 8 2) d (0, 0) DrawSrc)) == 64 then 0 else 1\n").unwrap();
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
        assert!(ir.contains("<4 x i32>") && ir.contains("load i128"));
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
fn draw_declarations_have_canonical_documentation() {
    common::assert_documented("Image.Draw", include_str!("../prelude/image/draw.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_draw", "helpers")
}
