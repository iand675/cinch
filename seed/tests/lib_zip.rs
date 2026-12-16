//! Zip archives against independent reference vectors from `tooling/zip_vectors.go`: stored
//! archives are reproduced byte for byte (directories, Unix modes, UTF-8 flags, comments,
//! extended timestamps) and read back; deflated and Zip64 archives are read, inflated and
//! checksum-verified; deflated writing round-trips; corruption is reported precisely.
mod common;
#[path = "common/deflate_oracle.rs"]
mod deflate_oracle;

use serde_json::Value;

/// Compile and run checks; the exit status is the first failing check, 200 if none.
fn run(checks: &[String]) {
    let dir = common::project("zip", &[
        ("text/zip.cinch", include_str!("../prelude/text/zip.cinch")),
        ("text/zlib.cinch", include_str!("../prelude/text/zlib.cinch")),
        ("text/flate.cinch", include_str!("../prelude/text/flate.cinch")),
        ("text/checksum.cinch", include_str!("../prelude/text/checksum.cinch")),
        ("text/adler32.cinch", include_str!("../prelude/text/adler32.cinch")),
        ("text/crc64.cinch", include_str!("../prelude/text/crc64.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_zip", "run"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(checks.join(",\n    ")).to_string())])),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing check; 200 means every check passed");
    common::cleanup(&dir);
}

/// Render an archive's entries as checked-language expectations.
fn entries(a: &Value) -> String {
    a["entries"].as_array().unwrap().iter().map(|e| format!(
        "Want {:?} {:?} {} {} {} {} {} ({}) {} {:?} {}",
        e["name"].as_str().unwrap(), e["comment"].as_str().unwrap(), e["method"], e["flags"], e["crc"], e["size"], e["packed"],
        e["modified"], e["mode"], e["data"].as_str().unwrap(), if e["timed"].as_bool().unwrap_or(false) { "True" } else { "False" }
    )).collect::<Vec<_>>().join(", ")
}

/// Stored archives are written identically and every archive reads back field for field.
#[test]
fn zip_matches_reference_archives() {
    let f: Value = serde_json::from_str(include_str!("fixtures/zip-vectors.json")).unwrap();
    let mut checks = Vec::new();
    for a in f["written"].as_array().unwrap() {
        checks.push(format!("archive-case True {:?} {:?} [{}]", a["archive"].as_str().unwrap(), a["comment"].as_str().unwrap(), entries(a)));
    }
    for a in f["read"].as_array().unwrap() {
        checks.push(format!("archive-case False {:?} {:?} [{}]", a["archive"].as_str().unwrap(), a["comment"].as_str().unwrap(), entries(a)));
    }
    checks.push("deflate-round-trip ()".into());
    checks.push("deflate-levels-round-trip ()".into());
    checks.push(format!("errors {:?}", f["written"][0]["archive"].as_str().unwrap()));
    run(&checks);
}

/// Deflated zip entries compress varied text/JSON with real LZ77 + Huffman DEFLATE
/// and interoperate with an independent PKZIP + DEFLATE decoder.
#[test]
fn zip_deflate_compresses_prose_and_interoperates_with_oracle() {
    let prose = "{\"event\":\"commit\",\"module\":\"Text.Zip\",\"codec\":\"deflate\",\"status\":\"ok\"}\n".repeat(120);
    let mut main_src = String::from(common::cinch_corpus::source("lib_zip", "zip_deflate_compresses_prose_and_interoperates_with_oracle"));
    let dir = common::project("zip_flate", &[
        ("text/zip.cinch", include_str!("../prelude/text/zip.cinch")),
        ("text/zlib.cinch", include_str!("../prelude/text/zlib.cinch")),
        ("text/flate.cinch", include_str!("../prelude/text/flate.cinch")),
        ("text/checksum.cinch", include_str!("../prelude/text/checksum.cinch")),
        ("text/adler32.cinch", include_str!("../prelude/text/adler32.cinch")),
        ("text/crc64.cinch", include_str!("../prelude/text/crc64.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
    ]);
    let prose_path = dir.join("prose.json");
    let archive_path = dir.join("out.zip");
    std::fs::write(&prose_path, prose.as_bytes()).unwrap();
    let esc = |p: &std::path::Path| p.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
    main_src = main_src
        .replace("PROSE_PATH", &esc(&prose_path))
        .replace("ARCHIVE_PATH", &esc(&archive_path));
    std::fs::write(dir.join("Main.cinch"), main_src).unwrap();
    assert_eq!(common::run(&dir, "Main.cinch"), 0, "zip deflate compression + round-trip check failed");

    let raw = std::fs::read(&archive_path).expect("read written zip archive");
    let want = prose.as_bytes();
    let archive = deflate_oracle::ZipArchive::open(&raw).expect("open zip archive with oracle");
    archive.verify_all().expect("CRC and decompression verification failed");
    assert_eq!(archive.comment, b"cinch-flate");
    for name in ["default.json", "best.json", "nocomp.json", "stored.json"] {
        let info = archive.entry(name).unwrap_or_else(|| panic!("missing entry {name}"));
        let decoded = archive.read(name).unwrap_or_else(|e| panic!("read {name}: {e}"));
        assert_eq!(decoded.as_slice(), want, "mismatch for {name}");
        if name == "default.json" || name == "best.json" {
            assert_eq!(info.compress_type, 8, "expected DEFLATE for {name}");
            assert!(
                (info.compress_size as usize) < want.len() / 10,
                "poor compression for {name}: {}/{}",
                info.compress_size,
                want.len()
            );
        } else if name == "stored.json" {
            assert_eq!(info.compress_type, 0, "expected STORED for {name}");
            assert_eq!(info.compress_size as usize, want.len());
        }
    }
    common::cleanup(&dir);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn zip_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Zip", include_str!("../prelude/text/zip.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_zip", "helpers")
}
