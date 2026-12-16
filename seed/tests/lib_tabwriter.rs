//! Elastic tabstop formatting against independent reference vectors from
//! `tooling/tabwriter_vectors.go`: eleven configurations (padding bytes, tab padding,
//! right alignment, debug bars, tab indentation, discarded empty columns, HTML filtering
//! and escape stripping) over sixteen inputs, including writes split mid-cell, form feeds,
//! escapes, multibyte text and vertical tabs. Each case checks the output released
//! before the final flush and the complete output.
mod common;

use serde_json::Value;

/// Run every fixture row through the checked consumer, in bounded batches.
#[test]
fn tabwriter_matches_reference_output_and_flush_points() {
    let rows: Value = serde_json::from_str(include_str!("fixtures/tabwriter-vectors.json")).unwrap();
    let checks = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let writes = row["writes"].as_array().unwrap().iter().map(|w| format!("{:?}", w.as_str().unwrap())).collect::<Vec<_>>().join(", ");
            format!(
                "tab-case {} {} {} {} {} [{writes}] {:?} {:?}",
                row["minimum"], row["tab_width"], row["padding"], row["byte"], row["flags"],
                row["early"].as_str().unwrap(), row["output"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(44) {
        let dir = common::project("tabwriter", &[
            ("text/tab-writer.cinch", include_str!("../prelude/text/tab-writer.cinch")),
            ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
            ("Main.cinch", &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tabwriter", "tabwriter_matches_reference_output_and_flush_points"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(batch.join(",\n    ")).to_string())])),
        ]);
        assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
        common::cleanup(&dir);
    }
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn tabwriter_declarations_have_canonical_documentation() {
    common::assert_documented("Text.TabWriter", include_str!("../prelude/text/tab-writer.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_tabwriter", "helpers")
}
