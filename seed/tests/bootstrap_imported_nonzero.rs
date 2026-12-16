//! Real emitted contracts are consumed by the compiled Cinch frontend.
mod common;
use cinch::interface::Iface;
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c) }
    }
    out.push('"'); out
}


#[test]
fn imported_structural_nonzero_uses_checked_argument_identity() {
    let source = common::project("nonzero_condition_source", &[
        ("A.cinch", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity")),
        ("Facade.cinch", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_2")),
        ("Main.cinch", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_3")),
    ]);
    common::check_library_fixture_native(&source, "Main.cinch").expect("emit portable preconditions");
    let read = |name: &str| Iface::from_json(&std::fs::read_to_string(source.join(format!("build/{name}.cinchif"))).unwrap()).unwrap();
    let a = read("A");
    let facade = read("Facade");
    let get = |iface: &Iface, name: &str| iface.exports.values.iter().find(|v| v.name == name).unwrap().resolved.clone();
    let need = get(&a, "need").expect("checked native NonZero contract");
    assert!(need.scheme.contains("NonZero n") && need.scheme.contains("n: Nat"), "{}", need.scheme);
    assert!(!need.scheme.contains('$'));
    assert_eq!(get(&facade, "require-value"), Some(need.clone()));
    assert_eq!(Iface::from_json(&a.to_json()).unwrap(), a);
    let scalar = get(&a, "scalar").expect("machine-value NonZero keeps its actual I64 carrier");
    assert!(scalar.scheme.contains("NonZero n") && scalar.scheme.contains("n: I64"), "{}", scalar.scheme);
    let reflected = get(&a, "reflected").expect("checked byte-length NonZero predicate closes over its actual buffer");
    assert!(reflected.scheme.contains("NonZero (b.bytesLen bytes)") && reflected.scheme.contains(common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_4")), "{}", reflected.scheme);
    let mut changed = a.clone();
    changed.exports.values.iter_mut().find(|v| v.name == "need").unwrap().resolved.as_mut().unwrap().scheme = need.scheme.replace("NonZero n", "n > 0");
    assert_ne!(changed.iface_hash(), a.iface_hash(), "structural predicate identity must participate in hashing");
    let dir = common::project("nonzero_condition_consumer", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.ImportedPreconditions.cinch")),
    ]);
    let mut rows = Vec::new();
    for file in std::fs::read_dir(source.join("build")).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|s| s == "cinchif") {
            let iface = Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if iface.module != "Main" {
                rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
            }
        }
    }
    rows.sort();
    std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    let exe = common::build(&dir, "Main.cinch", "imported-preconditions").expect("build imported precondition consumer");
    let cases = [
        (common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_24"), "answer: I64\n  answer = require-scalar (-1)", 0),
        (common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_25"), "bad: I64\n  bad = require-scalar 0", 4),
        (common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_26"), common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_5"), 0),
        (common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_27"), common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_28"), 4),
        ("primitive NonZero buffer", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_6"), 0),
        ("primitive NonZero requires condition", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_7"), 4),
        ("primitive NonZero wrong buffer", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_29"), 4),
        ("primitive NonZero shadowed buffer", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_30"), 4),
        ("primitive NonZero forwarded premise", "safe: (NonZero (measure b)) => (b: Bytes) -> Bytes\n  safe b = require-buffer b", 0),
        ("NonZero literal", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_31"), 0),
        ("NonZero rejects zero", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_32"), 4),
        ("NonZero actual guarded argument", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_8"), 0),
        ("NonZero wrong guarded identity", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_33"), 4),
        ("NonZero shadowed identity", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_9"), 4),
        ("NonZero ignored bad call", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_34"), 4),
        ("NonZero forwarded structural premise", "safe: (NonZero x) => (x: Nat) -> Nat\n  safe actual = require-value actual", 0),
        ("NonZero forwarded arithmetic premise", "safe: (x > 0) => (x: Nat) -> Nat\n  safe actual = require-value actual", 0),
        ("NonZero insufficient arithmetic premise", "bad: (x >= 0) => (x: Nat) -> Nat\n  bad actual = require-value actual", 4),
        ("NonZero integer negative literal", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_35"), 0),
        ("NonZero integer zero literal", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_36"), 4),
        ("NonZero rejects positive-or-zero unknown", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_10"), 4),
        ("NonZero two arguments", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_37"), 0),
        ("NonZero second argument zero", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_38"), 4),
        ("NonZero retained partial application", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_39"), 0),
        ("NonZero partial call still checks second argument", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_40"), 4),
        ("literal", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_41"), 0),
        ("branch", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_11"), 0),
        ("forwarded condition", "safe: (x > 0) => (x: Nat) -> Nat\n  safe actual = previous actual", 0),
        ("two arguments", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_42"), 0),
        ("partial application", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_43"), 0),
        ("mixed contexts", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_12"), 0),
        ("mixed contexts reject bad condition", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_13"), 4),
        ("rejected literal", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_44"), 4),
        ("ignored result", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_45"), 4),
        ("wrong argument", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_46"), 4),
        ("shadowed argument", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_14"), 4),
        ("reversed arguments", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_47"), 4),
        ("addition argument", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_15"), 0),
        ("addition guard", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_16"), 0),
        ("multiplication argument", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_17"), 0),
        ("insufficient arithmetic guard", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_18"), 4),
        ("integer subtraction argument", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_19"), 0),
        ("unsafe integer subtraction argument", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_20"), 4),
        ("shadowed comparison", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_21"), 4),
        ("lexical ordering dictionary is opaque", common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_22"), 4),
    ];
    for (name, body, wanted) in cases {
        let input = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_imported_nonzero", "imported_structural_nonzero_uses_checked_argument_identity_23"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &input).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "imported-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{name}: {input}\n{report}\n{}", String::from_utf8_lossy(&output.stderr));
        if wanted == 4 { assert!(report.contains("precondition is not established"), "{name}: {report}"); }
    }
    common::cleanup(&source); common::cleanup(&dir);
}
