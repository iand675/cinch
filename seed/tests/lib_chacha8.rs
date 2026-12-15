//! The ChaCha8 generator against the reference SDK's (`tooling/chacha8_vectors.go`): scripted draws of 64-bit
//! values and byte reads across block, reseed-period and partial-read boundaries, state encodings and
//! generators restored from them produce identical outputs; malformed encodings are refused. The kernels also
//! lower for other targets.
mod common;

use serde_json::Value;

/// Every script and refusal matches the reference.
#[test]
fn chacha8_matches_reference() {
    let f: Value = serde_json::from_str(include_str!("fixtures/chacha8-vectors.json")).unwrap();
    let mut rows = f["scripts"].as_array().unwrap().iter().map(|r| {
        let ops = r["ops"].as_array().unwrap().iter().map(|o| format!("{:?}", o.as_str().unwrap())).collect::<Vec<_>>().join(", ");
        let outs = r["outputs"].as_array().unwrap().iter().map(|o| format!("{:?}", o.as_str().unwrap())).collect::<Vec<_>>().join(", ");
        format!("script {:?} [{ops}] [{outs}]", r["seed"].as_str().unwrap())
    }).collect::<Vec<_>>();
    rows.extend(f["refused"].as_array().unwrap().iter().map(|r| {
        let (data, msg) = r.as_str().unwrap().split_once(' ').unwrap();
        format!("refused {data:?} {msg:?}")
    }));
    let dir = common::project("chacha8", &[
        ("data/chacha8.cinch", include_str!("../prelude/data/chacha8.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row; 200 means all passed");
    common::cleanup(&dir);
}

/// The kernels lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn chacha8_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Data.ChaCha8", include_str!("../prelude/data/chacha8.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import data/chacha8\n-- | Reach the kernels.\nmain: Int\nmain = case chacha8-new (bytes-new 32) of\n  Ok g -> (case chacha8-read g 300 of (b, h) -> (if bytes-len b == 300 then 0 else 2))\n  Err e -> 1\n").unwrap();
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
        assert!(ir.contains("<4 x i32>"));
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
fn chacha8_declarations_have_canonical_documentation() {
    common::assert_documented("Data.ChaCha8", include_str!("../prelude/data/chacha8.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_chacha8", "helpers")
}
