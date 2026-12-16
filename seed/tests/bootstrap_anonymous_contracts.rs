//! The compiled Cinch checker consumes checked anonymous contracts.
mod common;
use cinch::interface::Iface;
fn definition_src() -> &'static str { common::cinch_corpus::source("bootstrap_anonymous_contracts", "definition") }
fn facade_src() -> &'static str { common::cinch_corpus::source("bootstrap_anonymous_contracts", "facade") }
fn producer() -> std::path::PathBuf {
    let dir = common::project("anonymous_contract_producer", &[
        ("A.cinch", definition_src()), ("Facade.cinch", facade_src()),
        ("Main.cinch", common::cinch_corpus::source("bootstrap_anonymous_contracts", "producer")),
    ]);
    common::check_library_fixture_native(&dir, "Main.cinch").expect("check real anonymous refinement definitions");
    dir
}
fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c) }
    }
    out.push('"'); out
}
fn manifest(source: &std::path::Path, target: &std::path::Path) {
    let mut rows = Vec::new();
    for file in std::fs::read_dir(source.join("build")).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|s| s == "cinchif") {
            let iface = Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if iface.module != "Main" { rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string()))); }
        }
    }
    rows.sort();
    std::fs::write(target.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
}

#[test]
fn imported_anonymous_results_and_arguments_keep_their_meaning() {
    let source = producer();
    let dir = common::project("anonymous_contract_consumer", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RefinementClosure.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "anonymous-contracts").expect("compile the Cinch interface consumer");
    manifest(&source, &dir);
    for (name, body, status) in [
        ("result names argument", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_3"), 0),
        ("argument appears before result", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_4"), 0),
        ("result equality uses actual argument", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_5"), 0),
        ("fresh result avoids argument collision", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_6"), 0),
        ("bare structural result needs projection", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_7"), 4),
        ("explicit projection preserves the carrier", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_8"), 0),
        ("anonymous parameter accepts proven value", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_9"), 0),
        ("anonymous parameter rejects zero", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_10"), 4),
        ("negative mathematical result", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_11"), 0),
        ("argument-only condition keeps result independent", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_12"), 0),
        ("exported bound cannot strengthen", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_13"), 4),
        ("equality cannot change argument identity", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_14"), 4),
        ("negative bound cannot hold of Nat", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_15"), 4),
        ("positive result cannot prove stronger bound", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_16"), 4),
        ("result names refined argument carrier", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_17"), 0),
        ("refined argument still rejects zero", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_18"), 4),
        ("real remainder retains result bound", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_19"), 0),
        ("real remainder rejects zero divisor", common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_20"), 4),
    ] {
        std::fs::write(dir.join("source.cinch"), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning"), &[("_n_body", &(body).to_string())])).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(status), "{name}: {report}\n{}", String::from_utf8_lossy(&output.stderr));
        if status == 0 { assert!(report.is_empty(), "{name}: {report}"); }
        else {
            let found = if name == "bare structural result needs projection" {
                report.contains(common::cinch_corpus::source("bootstrap_anonymous_contracts", "imported_anonymous_results_and_arguments_keep_their_meaning_2"))
            } else {
                report.contains("refinement predicate is not established")
                    || report.contains("source refinement does not flow to the target")
            };
            assert!(found, "{name}: {report}");
        }
        eprintln!("anonymous contract case passed: {name}");
    }
    common::cleanup(&source); common::cleanup(&dir);
}
