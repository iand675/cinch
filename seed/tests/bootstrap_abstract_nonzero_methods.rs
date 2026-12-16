//! Generic method carriers defer formation without inventing arithmetic facts.
mod common;
use cinch::interface::Iface;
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
fn real_div_and_rem_contracts_keep_abstract_carriers_until_specialization() {
    let producer = common::project("abstract_nonzero_producer", &[
        ("Main.cinch", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization")),
    ]);
    common::check_library_fixture_native(&producer, "Main.cinch").expect("produce actual generic arithmetic contracts");
    let arithmetic = Iface::from_json(&std::fs::read_to_string(producer.join("build/Algebra.Arithmetic.cinchif")).unwrap()).unwrap();
    for name in ["Div", "Rem"] {
        let signature = arithmetic.exports.signatures.iter().find(|s| s.name == name).unwrap();
        let method = signature.methods.first().unwrap().resolved.as_ref().expect("resolved defining method contract");
        assert!(method.scheme.contains("(a :: Type)") && method.scheme.contains("Algebra.Arithmetic.NonZero a"), "{name}: {}", method.scheme);
        assert!(method.nominals.iter().any(|row| row.identity == "Algebra.Arithmetic.NonZero" && row.refinement.is_some()));
    }
    let dir = common::project("abstract_nonzero_consumer", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RefinementClosure.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "abstract-nonzero").expect("compile actual Cinch method consumer");
    manifest(&producer, &dir);
    for (name, body, status, diagnostic) in [
        ("generic refined identity", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_2"), 0, ""),
        ("generic Div given", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_3"), 0, ""),
        ("generic Rem given", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_4"), 0, ""),
        ("expected generic result checks first literal", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_5"), 0, ""),
        ("expected generic curried result", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_6"), 0, ""),
        ("expected higher order result", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_7"), 0, ""),
        ("explicit Int argument cannot become Nat", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_15"), 4, "mismatch"),
        ("expected result retains effects", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_8"), 0, ""),
        ("expected result cannot erase effects", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_9"), 4, "effect"),
        ("Nat Div specialization", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_16"), 0, ""),
        ("Nat Rem specialization", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_17"), 0, ""),
        ("Nat Div rejects zero", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_18"), 4, "refinement predicate is not established"),
        ("Nat Rem rejects zero", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_19"), 4, "refinement predicate is not established"),
        ("abstract carrier grants no Nat facts", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_10"), 4, "refinement predicate is not established"),
        ("abstract carrier identities stay distinct", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_11"), 4, "mismatch"),
        ("float carrier accepted", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_12"), 0, ""),
        ("Bool carrier remains refused", common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_13"), 4, "`NonZero` decides numeric values (`Nat`, `Int`, machine integers, `F32`, `F64`), not `Bool`"),
    ] {
        std::fs::write(dir.join("source.cinch"), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_abstract_nonzero_methods", "real_div_and_rem_contracts_keep_abstract_carriers_until_specialization_14"), &[("_n_body", &(body).to_string())])).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(status), "{name}: {report}\n{}", String::from_utf8_lossy(&output.stderr));
        if status == 0 { assert!(report.is_empty(), "{name}: {report}"); }
        else { assert!(report.contains(diagnostic), "{name}: {report}"); }
        eprintln!("abstract NonZero method case passed: {name}");
    }
    common::cleanup(&producer); common::cleanup(&dir);
}
