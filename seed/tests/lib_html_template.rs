//! Contextual HTML templates against the reference SDK (`tooling/html_template_vectors.go`):
//! HTML text, comments, double/single/unquoted attributes, attribute names, URL attributes
//! (safe schemes vs javascript:/vbscript:/data:/ftp:), srcset, `<script>` JS values/strings/
//! template literals/regexps/comments, event handlers, `<style>` and `style=` CSS contexts,
//! RCDATA (`<title>`/`<textarea>`), safe typed wrappers (`HTML`, `HTMLAttr`, `CSS`, `JS`,
//! `JSStr`, `URL`, `Srcset`), control flow (`if`, `with`, `range` with `break`/`continue`,
//! `define`, `block`, `template` with context mangling and recursion), pipelines, custom
//! delimiters, missing-key modes, and parse/escape/exec error stages.
mod common;

use serde_json::Value;

/// Hex of a string's bytes.
fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

/// Compile and run batches of fixture rows in one shared project directory so library interfaces
/// compile once; each batch exits 200 if every row passes, or the first failing row index.
fn run_batches(batches: &[(&[String], &[String])]) {
    let dir = common::project("html_template", &[
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("data/unicode/kernel.cinch", include_str!("../prelude/data/unicode/kernel.cinch")),
        ("data/unicode/tables.cinch", include_str!("../prelude/data/unicode/tables.cinch")),
        ("text/builder.cinch", include_str!("../prelude/text/builder.cinch")),
        ("text/json.cinch", include_str!("../prelude/text/json.cinch")),
        ("text/lex.cinch", include_str!("../prelude/text/lex.cinch")),
        ("text/parse.cinch", include_str!("../prelude/text/parse.cinch")),
        ("text/scan.cinch", include_str!("../prelude/text/scan.cinch")),
        ("text/html.cinch", include_str!("../prelude/text/html.cinch")),
        ("text/template.cinch", include_str!("../prelude/text/template.cinch")),
        ("text/html-template.cinch", include_str!("../prelude/text/html-template.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
    ]);
    for (batch_idx, (rows, names)) in batches.iter().enumerate() {
        let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_html_template", "run_batches"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())]);
        std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main.cinch");
        let code = common::run(&dir, "Main.cinch");
        if code != 200 {
            common::cleanup(&dir);
            let failed = names.get(code as usize).map(|s| s.as_str()).unwrap_or("<unknown>");
            panic!("batch {batch_idx}: row {code} ({failed}) failed (expected 200)");
        }
    }
    common::cleanup(&dir);
}

/// Every reference HTML template renders the exact same bytes or fails at the same stage.
#[test]
fn html_templates_match_reference_outputs() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/html-template-vectors.json")).unwrap();
    let arr = cases.as_array().unwrap();
    assert!(arr.len() >= 100, "expected at least 100 reference vectors, got {}", arr.len());
    let rows = arr.iter().map(|c| {
        let f = |k: &str| format!("(t \"{}\")", hex(c[k].as_str().unwrap()));
        format!("case-row {} {} {} {} {} {} {}", f("text"), f("data"), f("left"), f("right"), f("missingkey"), f("output"), f("error"))
    }).collect::<Vec<_>>();
    let names = arr.iter().map(|c| c["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let batches: Vec<(&[String], &[String])> = rows.chunks(30).zip(names.chunks(30)).collect();
    run_batches(&batches);
}

/// Template sets: named execution, redefinition, safe helpers, JSON bridge, and standalone escapers.
#[test]
fn html_template_sets_and_helpers_behave() {
    let rows = vec!["sets ()".to_string()];
    let names = vec!["sets".to_string()];
    run_batches(&[(&rows, &names)]);
}

/// Every public and private declaration has canonical module-owned documentation and uses zero inline LLVM.
#[test]
fn html_template_documented_and_pure_cinch() {
    let src = include_str!("../prelude/text/html-template.cinch");
    common::assert_documented("Text.HtmlTemplate", src);
    assert!(!src.contains("llvm {"), "Text.HtmlTemplate must not contain inline LLVM");
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_html_template", "helpers")
}
