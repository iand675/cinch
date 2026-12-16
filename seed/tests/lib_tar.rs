//! Tape archives against independent reference vectors from `tooling/tar_vectors.go`.
//! Archives produced by the reference writer (USTAR, prefix splitting, PAX for long or
//! non-ASCII names, large ids, negative times and extra records) must be reproduced byte for
//! byte and read back field for field; GNU, PAX-global and V7 archives must read correctly.
//! Malformed archives report precise errors.
mod common;

use serde_json::Value;

/// Render one fixture entry as a checked-language description.
fn describe(e: &Value) -> String {
    let records = e["records"].as_array().map(|rs| rs.iter().map(|r| format!("({:?}, {:?})", r[0].as_str().unwrap(), r[1].as_str().unwrap())).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    format!(
        "Spec {} {:?} {:?} {} {} {} {} ({}) {:?} {:?} {} {} {:?} [{records}]",
        e["kind"], e["name"].as_str().unwrap(), e["link"].as_str().unwrap(), e["mode"], e["uid"], e["gid"], e["size"],
        e["mtime"].as_i64().unwrap().to_string().replace('-', "0 - "), e["uname"].as_str().unwrap(), e["gname"].as_str().unwrap(),
        e["major"], e["minor"], e["data"].as_str().unwrap()
    )
}

/// Compile and run checks; the exit status is the first failing check, 200 if none.
fn run(checks: &[String]) {
    let dir = common::project("tar", &[
        ("text/tar.cinch", include_str!("../prelude/text/tar.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tar", "run"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(checks.join(",\n    ")).to_string())])),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing check; 200 means every check passed");
    common::cleanup(&dir);
}

/// Reference-written archives are reproduced exactly and read back field for field.
#[test]
fn tar_writer_reproduces_reference_archives_and_reader_reads_them() {
    let f: Value = serde_json::from_str(include_str!("fixtures/tar-vectors.json")).unwrap();
    let checks = f["written"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| format!("archive-case True {:?} [{}]", a["archive"].as_str().unwrap(), a["entries"].as_array().unwrap().iter().map(describe).collect::<Vec<_>>().join(", ")))
        .collect::<Vec<_>>();
    run(&checks);
}

/// GNU long names and links, PAX global headers, base-256 numbers and V7 headers read correctly.
#[test]
fn tar_reader_handles_gnu_global_and_v7_archives() {
    let f: Value = serde_json::from_str(include_str!("fixtures/tar-vectors.json")).unwrap();
    let checks = f["read"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| format!("archive-case False {:?} [{}]", a["archive"].as_str().unwrap(), a["entries"].as_array().unwrap().iter().map(describe).collect::<Vec<_>>().join(", ")))
        .collect::<Vec<_>>();
    run(&checks);
}

/// Truncation, corrupted checksums, stray data after a zero block, bad PAX and unrepresentable fields.
#[test]
fn tar_errors_are_precise() {
    let f: Value = serde_json::from_str(include_str!("fixtures/tar-vectors.json")).unwrap();
    let archive = f["written"][0]["archive"].as_str().unwrap();
    run(&[format!("errors {archive:?}")]);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn tar_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Tar", include_str!("../prelude/text/tar.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_tar", "helpers")
}
