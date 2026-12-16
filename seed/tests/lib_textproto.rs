//! Text protocol framing against independent reference vectors from `tooling/textproto_vectors.go`:
//! canonical header keys, MIME header blocks (with continuations, repeats and malformed lines),
//! status lines, multi-line responses, and dot decoding and encoding.
mod common;

use serde_json::Value;

/// Compile and run checks; the exit status is the first failing check, 200 if none.
fn run(checks: &[String]) {
    let dir = common::project("textproto", &[
        ("text/text-proto.cinch", include_str!("../prelude/text/text-proto.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_textproto", "run"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(checks.join(",\n    ")).to_string())])),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing check; 200 means every check passed");
    common::cleanup(&dir);
}

/// Hex string of a JSON string value.
fn s(v: &Value) -> String {
    format!("{:?}", v.as_str().unwrap())
}

/// Every reference vector in one run.
#[test]
fn textproto_matches_reference_framing() {
    let f: Value = serde_json::from_str(include_str!("fixtures/textproto-vectors.json")).unwrap();
    let mut checks = Vec::new();
    for pair in f["canonical"].as_array().unwrap() {
        checks.push(format!("canonical-case {} {}", s(&pair[0]), s(&pair[1])));
    }
    for row in f["headers"].as_array().unwrap() {
        let fields = row["fields"].as_array().map(|fs| fs.iter().map(|f| {
            let values = f.as_array().unwrap();
            format!("({}, [{}])", s(&values[0]), values[1..].iter().map(s).collect::<Vec<_>>().join(", "))
        }).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        checks.push(format!("header-case {} {} [{fields}] {}", s(&row["input"]), if row["ok"].as_bool().unwrap() { "True" } else { "False" }, s(&row["rest"])));
    }
    for row in f["codes"].as_array().unwrap() {
        checks.push(format!("code-case {} {} {} {} {} {}", s(&row["input"]), row["expected"], if row["multi"].as_bool().unwrap() { "True" } else { "False" },
            if row["ok"].as_bool().unwrap() { "True" } else { "False" }, row["code"], s(&row["message"])));
    }
    for row in f["dot_reads"].as_array().unwrap() {
        checks.push(format!("dot-read-case {} {} {}", s(&row["input"]), if row["ok"].as_bool().unwrap() { "True" } else { "False" }, s(&row["output"])));
    }
    for row in f["dot_writes"].as_array().unwrap() {
        checks.push(format!("hex (dot-encode (input {})) == {}", s(&row["input"]), s(&row["output"])));
    }
    checks.push("header-api ()".into());
    run(&checks);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn textproto_declarations_have_canonical_documentation() {
    common::assert_documented("Text.TextProto", include_str!("../prelude/text/text-proto.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_textproto", "helpers")
}
