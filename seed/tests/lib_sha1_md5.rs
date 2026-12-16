//! Independent SHA-1 and MD5 digests, persistent checkpoints and hashing streams.
//! Fixtures come from `tooling/sha1_md5_vectors.py` (hashlib digests and separate
//! Python compression models for checkpoint bytes).
mod common;

use cinch::driver::Mode;
use serde_json::Value;

/// One algorithm's module pair and naming stem.
struct Algorithm {
    stem: &'static str,
    module: &'static str,
    text: &'static str,
    effect: &'static str,
    size: usize,
    checkpoint: usize,
}

const SHA1: Algorithm = Algorithm {
    stem: "sha1",
    module: "Sha1",
    text: include_str!("../prelude/text/sha1.cinch"),
    effect: include_str!("../prelude/effect/sha1.cinch"),
    size: 20,
    checkpoint: 96,
};

const MD5: Algorithm = Algorithm {
    stem: "md5",
    module: "Md5",
    text: include_str!("../prelude/text/md5.cinch"),
    effect: include_str!("../prelude/effect/md5.cinch"),
    size: 16,
    checkpoint: 92,
};

/// Execute real portable source with bounded live memory and separate poisoned-free validation.
fn run(algorithm: &Algorithm, body: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, source) in [
        (format!("text/{}", algorithm.stem), algorithm.text),
        (format!("effect/{}", algorithm.stem), algorithm.effect),
        ("text/binary".into(), include_str!("../prelude/text/binary.cinch")),
        ("text/hex".into(), include_str!("../prelude/text/hex.cinch")),
        ("effect/stream".into(), include_str!("../prelude/effect/stream.cinch")),
        ("data/bytes/word".into(), include_str!("../prelude/data/bytes/word.cinch")),
    ] {
        let path = directory.path().join(format!("{name}.cinch"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let helpers = helpers_src().replace("ALG", algorithm.stem).replace("MODULE", algorithm.module)
        .replace("DIGEST_SIZE", &algorithm.size.to_string()).replace("CHECKPOINT_SIZE", &algorithm.checkpoint.to_string());
    std::fs::write(
        directory.path().join("Main.cinch"),
        common::cinch_corpus::fill(&common::cinch_corpus::source("lib_sha1_md5", "run"), &[("_n_helpers", &(helpers).to_string()), ("_n_body", &(body).to_string())]),
    )
    .unwrap();
    let exe = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile { reclaim: true, rc_debug: true, ..cinch::core::TargetProfile::native() };
    common::drive_with_profile(Mode::Build, cinch::check::StageMode::Refresh, directory.path(), "Main.cinch", Some(exe.clone()), &profile).unwrap();
    for debug in [false, true] {
        let output = std::process::Command::new(&exe)
            .env("CINCH_RC_DEBUG", if debug { "1" } else { "0" })
            .env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_STACK_SIZE", "8M")
            .env("CINCH_HEAP_LIMIT", if debug { "256M" } else { "32M" })
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{} debug={debug}: {}", algorithm.stem, String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
    }
}

/// Read fixed independent results without requiring any reference toolchain during tests.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/sha1-md5-vectors.json")).unwrap()
}

/// Rows of the fixture section that belong to one algorithm.
fn rows<'a>(f: &'a Value, section: &str, algorithm: &Algorithm) -> Vec<&'a Value> {
    f[section].as_array().unwrap().iter().filter(|row| row["algorithm"] == algorithm.stem).collect()
}

/// Whole-buffer digests, padding boundaries, checkpoints and every requested split match independent bytes.
#[test]
fn sha1_and_md5_match_independent_digest_checkpoint_and_split_vectors() {
    let f = fixture();
    for algorithm in [&SHA1, &MD5] {
        let checks = rows(&f, "valid", algorithm)
            .iter()
            .map(|row| {
                let points = row["splits"].as_array().unwrap().iter().map(Value::to_string).collect::<Vec<_>>().join(",");
                format!(
                    "valid-case {} {} {:?} {:?} {} {:?} [{points}]",
                    row["size"],
                    if row["fill"].as_bool().unwrap() { "True" } else { "False" },
                    row["digest"].as_str().unwrap(),
                    row["saved"].as_str().unwrap(),
                    row["mid"],
                    row["checkpoint"].as_str().unwrap(),
                )
            })
            .collect::<Vec<_>>();
        run(algorithm, &format!("all [{}]", checks.join(",\n")));
    }
}

/// Identifier checks precede exact-size checks, and accepted checkpoints round-trip exactly.
#[test]
fn sha1_and_md5_checkpoint_errors_match_independent_identifier_and_size_checks() {
    let f = fixture();
    for algorithm in [&SHA1, &MD5] {
        let checks = rows(&f, "loads", algorithm)
            .iter()
            .map(|row| {
                let kind = match row["kind"].as_str().unwrap() {
                    "" => 0,
                    "identifier" => 1,
                    "size" => 2,
                    other => panic!("{other}"),
                };
                format!("load-case {:?} {kind}", row["input"].as_str().unwrap())
            })
            .collect::<Vec<_>>();
        run(algorithm, &format!("all [{}] && aliases ()", checks.join(",\n")));
    }
}

/// Explicit and generic writes and bounded copies agree and reject zero chunks before reading.
#[test]
fn sha1_and_md5_streams_preserve_digests_counts_and_source_continuations() {
    for algorithm in [&SHA1, &MD5] {
        run(algorithm, "stream-case () && zero-copy ()");
    }
}

/// The SHA-1 SIMD schedule and SHA-1/MD5 rotate and byte-order kernels remain legal on 32-bit and non-x86 object targets.
#[test]
fn sha1_and_md5_kernels_compile_for_wasm_arm_and_big_endian_targets() {
    let directory = tempfile::tempdir().unwrap();
    for algorithm in [&SHA1, &MD5] {
        for (triple, arch, endian) in [
            ("wasm32-unknown-unknown", "wasm32", "little"),
            ("aarch64-unknown-linux-gnu", "aarch64", "little"),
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
            let project = directory.path().join(format!("{}-{arch}", algorithm.stem));
            std::fs::create_dir_all(&project).unwrap();
            for (name, text) in [
                (format!("text/{}", algorithm.stem), algorithm.text),
                ("text/binary".into(), include_str!("../prelude/text/binary.cinch")),
            ] {
                let path = project.join(format!("{name}.cinch"));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            std::fs::write(
                project.join("Main.cinch"),
                common::cinch_corpus::fill(&common::cinch_corpus::source("lib_sha1_md5", "sha1_and_md5_kernels_compile_for_wasm_arm_and_big_endian_targets"), &[("_p0", &(algorithm.stem).to_string()), ("_p1", &(algorithm.stem).to_string()), ("_p2", &(algorithm.size).to_string())]),
            )
            .unwrap();
            let ir_path = project.join("program.ll");
            let entry = project.join("Main.cinch");
            let ir = std::thread::Builder::new()
                .stack_size(256 * 1024 * 1024)
                .spawn(move || {
                    cinch::driver::driver_with_profile_opts(Mode::EmitIr, cinch::check::StageMode::Refresh, &entry, Some(&ir_path), &profile, &cinch::driver::DriverOptions::default())
                        .map(|_| std::fs::read_to_string(&ir_path).unwrap())
                })
                .unwrap()
                .join()
                .unwrap()
                .unwrap();
            if algorithm.stem == "sha1" {
                assert!(ir.contains("<4 x i32>") && ir.contains("call <4 x i32> @llvm.fshl.v4i32"));
            } else {
                assert!(ir.contains("call i32 @llvm.fshl.i32"));
            }
            if endian == "big" {
                assert!(ir.contains("call i128 @llvm.bswap.i128"));
            }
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
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn sha1_and_md5_declarations_have_canonical_documentation() {
    for algorithm in [&SHA1, &MD5] {
        common::assert_documented(&format!("Text.{}", algorithm.module), algorithm.text);
        common::assert_documented(&format!("Effect.{}", algorithm.module), algorithm.effect);
    }
}

/// Checked consumers; ALG, MODULE and the sizes are substituted per algorithm.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_sha1_md5", "helpers")
}
