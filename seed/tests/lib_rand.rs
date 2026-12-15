//! Pseudorandom distributions against the reference SDK's generators (`tooling/rand_vectors.go`): scripted
//! batches of raw, bounded, float, permutation, shuffle, normal, exponential and Zipf draws from PCG and
//! ChaCha8 sources produce identical outputs draw for draw; PCG state encodings round-trip and malformed ones
//! are refused; invalid Zipf parameters are refused. The kernels also lower for other targets.
mod common;

use serde_json::Value;

/// A Cinch operation constructor from a fixture operation.
fn op(o: &Value) -> String {
    let args: Vec<u64> = o["args"].as_array().map(|a| a.iter().map(|v| v.as_u64().unwrap()).collect()).unwrap_or_default();
    let n = args.last().copied().unwrap_or(0);
    let mut lead: Vec<u64> = if args.is_empty() { vec![] } else { args[..args.len() - 1].to_vec() };
    lead.resize(3, 0);
    format!("Op {:?} {} {} {} {n}", o["name"].as_str().unwrap(), lead[0], lead[1], lead[2])
}

/// Every script, refusal and Zipf parameter check matches the reference.
#[test]
fn rand_matches_reference() {
    let f: Value = serde_json::from_str(include_str!("fixtures/rand-vectors.json")).unwrap();
    let mut rows = Vec::new();
    for s in f["scripts"].as_array().unwrap() {
        let ops = s["ops"].as_array().unwrap().iter().map(op).collect::<Vec<_>>().join(", ");
        let outs = s["outputs"].as_array().unwrap().iter().map(|o| format!("{:?}", o.as_str().unwrap())).collect::<Vec<_>>().join(", ");
        if s["kind"] == "pcg" {
            let seed = s["seed"].as_array().unwrap();
            rows.push(format!("run-pcg (pcg-new {} {}) [{ops}] [{outs}] (bytes-new 0)", seed[0], seed[1]));
        } else {
            rows.push(format!("chacha-script {:?} [{ops}] [{outs}]", s["chacha"].as_str().unwrap()));
        }
    }
    for r in f["refused"].as_array().unwrap() {
        let (data, msg) = r.as_str().unwrap().split_once(' ').unwrap();
        rows.push(format!("refused {data:?} {msg:?}"));
    }
    let zipf = f["zipf_refused"].as_array().unwrap();
    for (i, (s, v)) in [("0x3FF0000000000000", "0x3FF0000000000000"), ("0x4000000000000000", "0x3FE0000000000000"), ("0x4000000000000000", "0x3FF0000000000000")].iter().enumerate() {
        rows.push(format!("zipf-refused {s} {v} {}", if zipf[i].as_bool().unwrap() { "True" } else { "False" }));
    }
    let dir = common::project("rand", &[
        ("data/rand.cinch", include_str!("../prelude/data/rand.cinch")),
        ("data/chacha8.cinch", include_str!("../prelude/data/chacha8.cinch")),
        ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
        ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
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
fn rand_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Data.Rand", include_str!("../prelude/data/rand.cinch")),
            ("Data.ChaCha8", include_str!("../prelude/data/chacha8.cinch")),
            ("Data.Float", include_str!("../prelude/data/float.cinch")),
            ("Data.Array", include_str!("../prelude/data/array.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import data/rand\n-- | Reach the kernels.\nmain: Int\nmain = case rand-norm-float64 (pcg-new 1 2) of\n  (x, g) -> (case rand-exp-float64 g of (y, h) -> (case rand-perm h 10 of (p, k) -> (if flt-f64 (add-f64 x y) 100 then 0 else 1)))\n").unwrap();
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
        assert!(ir.contains("switch ") && ir.contains("mul i128"));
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

/// Sources seeded from the operating system are independent: two of each kind draw different values.
#[test]
fn entropy_seeded_sources_differ() {
    let dir = common::project("rand-effect", &[
        ("effect/rand.cinch", include_str!("../prelude/effect/rand.cinch")),
        ("effect/random.cinch", include_str!("../prelude/effect/random.cinch")),
        ("data/rand.cinch", include_str!("../prelude/data/rand.cinch")),
        ("data/chacha8.cinch", include_str!("../prelude/data/chacha8.cinch")),
        ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
        ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("Main.cinch", common::cinch_corpus::source("lib_rand", "entropy_seeded_sources_differ")),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn rand_declarations_have_canonical_documentation() {
    common::assert_documented("Data.Rand", include_str!("../prelude/data/rand.cinch"));
    common::assert_documented("Effect.Rand", include_str!("../prelude/effect/rand.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_rand", "helpers")
}
