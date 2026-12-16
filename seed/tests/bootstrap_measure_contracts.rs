//! Actual versioned measure contracts are consumed and rechecked by compiled Cinch.
mod common;
use cinch::interface::Iface;
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c) }
    }
    out.push('"'); out
}
fn fixture(changed: bool) -> Vec<Iface> {
    let source = common::cinch_corpus::source("bootstrap_measure_contracts", "fixture");
    let source = if changed { source.replace("InRange 1 4 Nat", "InRange 5 7 Nat").replace("then 1 else 4", "then 5 else 7") } else { source.to_string() };
    let (_, interfaces) = cinch::driver::check_sources_ifaces(&source, "actual-measure-contracts.cinch").unwrap();
    let a = interfaces.iter().find(|i| i.module == "A").unwrap();
    assert!(a.exports.values.iter().all(|v| v.name != "hidden"), "private measure has no source export");
    let cap = a.exports.values.iter().find(|v| v.name == "cap").unwrap().resolved.as_ref().unwrap();
    assert_eq!(cap.measures[0].identity, "A.hidden");
    interfaces
}
fn refresh_hashes(interfaces: &mut [Iface]) {
    for _ in 0..=interfaces.len() {
        let hashes: std::collections::BTreeMap<_, _> = interfaces.iter().map(|i| (i.module.clone(), i.iface_hash())).collect();
        let mut changed = false;
        for iface in interfaces.iter_mut() {
            for reference in &mut iface.imports {
                let current = &hashes[&reference.module];
                if reference.iface_hash != *current { reference.iface_hash = current.clone(); changed = true; }
            }
        }
        if !changed { return }
    }
    panic!("fixture interface hashes did not converge");
}
fn alter_width_contract(interfaces: &mut [Iface], wrong_scheme: bool) {
    use cinch::total::{CheckedGraph, Expr, Sort};
    for iface in interfaces.iter_mut() {
        for value in &mut iface.exports.values {
            if value.symbol == "A.width" {
                if wrong_scheme {
                    let resolved = value.resolved.as_mut().unwrap();
                    resolved.scheme = "(Int -> Int)".into(); resolved.nominals.clear();
                } else if let Some(graph) = &value.total_body {
                    let mut definitions: Vec<_> = graph.definitions().cloned().collect();
                    definitions.iter_mut().find(|d| d.identity == "A.hidden").unwrap().body = Expr::Number { sort: Sort::Nat, decimal: "2".into() };
                    value.total_body = Some(CheckedGraph::check(definitions).unwrap().closure(["A.width"]).unwrap());
                }
            }
            if let Some(resolved) = &mut value.resolved {
                for measure in &mut resolved.measures {
                    if measure.identity == "A.width" {
                        if wrong_scheme { measure.resolved.scheme = "(Int -> Int)".into(); measure.resolved.nominals.clear(); }
                        else {
                            let mut definitions: Vec<_> = measure.total_body.definitions().cloned().collect();
                            definitions.iter_mut().find(|d| d.identity == "A.hidden").unwrap().body = Expr::Number { sort: Sort::Nat, decimal: "2".into() };
                            measure.total_body = CheckedGraph::check(definitions).unwrap().closure(["A.width"]).unwrap();
                        }
                    }
                }
            }
        }
    }
    refresh_hashes(interfaces);
}
fn write_interfaces(dir: &std::path::Path, tag: &str, interfaces: &[Iface]) {
    let folder = dir.join(tag); std::fs::create_dir_all(&folder).unwrap();
    let mut rows = Vec::new();
    for iface in interfaces.iter().filter(|i| i.module != "Main") {
        let path = folder.join(format!("{}.cinchif", iface.module));
        std::fs::write(&path, iface.to_json()).unwrap();
        rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
    }
    rows.sort();
    std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
}
#[test]
fn compiled_cinch_checks_actual_imported_measures_and_changed_bodies() {
    let dir = common::project("measure_consumer", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.MeasureContracts.cinch")),
    ]);

    let exe = common::build(&dir, "Main.cinch", "measure-contracts").expect("build actual measure consumer");
    for changed in [false, true] {
        write_interfaces(&dir, if changed { "changed" } else { "original" }, &fixture(changed));
        let cases = [
            ("private measure", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_7"), if changed { 4 } else { 0 }),
            ("ordinary retained call", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_8"), 0),
            ("same actual argument", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_9"), 0),
            ("wrong actual argument", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_10"), 4),
            ("checked local body retains its true precondition", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies"), 0),
            ("local body cannot establish a false result", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_2"), 4),
            ("local body keeps its actual argument", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_3"), 4),
            ("recursive helper supplies no numeric authority", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_4"), 4),
            ("private source name remains private", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_11"), 4),
            ("real encoding header", common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_12"), 0),
        ];
        for (name, body, wanted) in cases {
            if changed && name == "wrong actual argument" { continue; }
            let input = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_5"), &[("_n_body", &(body).to_string())]);
            std::fs::write(dir.join("source.cinch"), &input).unwrap();
            let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
            let report = common::read_output(&dir, "imported-report.txt");
            assert_eq!(output.status.code(), Some(wanted), "{name}, changed={changed}: {input}\n{report}\n{}", String::from_utf8_lossy(&output.stderr));
        }
    }
    for (tag, wrong_scheme, wanted) in [("wrong-full-scheme", true, 4), ("conflicting-private-dependency", false, 90)] {
        let mut interfaces = fixture(false);
        alter_width_contract(&mut interfaces, wrong_scheme);
        for iface in &interfaces { Iface::from_json(&iface.to_json()).expect("individually structurally valid adversarial payload"); }
        write_interfaces(&dir, tag, &interfaces);
        std::fs::write(dir.join("source.cinch"), common::cinch_corpus::source("bootstrap_measure_contracts", "compiled_cinch_checks_actual_imported_measures_and_changed_bodies_6")).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(output.status.code(), Some(wanted), "{tag}: {}", common::read_output(&dir, "imported-report.txt"));
    }
    common::cleanup(&dir);
}
