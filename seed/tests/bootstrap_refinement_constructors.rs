//! Explicit refinement introduction retains checked erased evidence and payload identity.
mod common;
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c) }
    }
    out.push('"'); out
}
#[test]
fn compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity() {
    let dir = common::project("refinement_constructor_consumer", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RefinementConstructors.cinch")),
    ]);

    let (_, interfaces) = cinch::driver::check_sources_ifaces(common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity"), "refinement-constructor-base.cinch").unwrap();
    let mut rows = Vec::new();
    let folder = dir.join("interfaces"); std::fs::create_dir_all(&folder).unwrap();
    for iface in interfaces.iter().filter(|i| i.module != "Main") {
        let path = folder.join(format!("{}.cinchif", iface.module));
        std::fs::write(&path, iface.to_json()).unwrap();
        rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
    }
    rows.sort();
    std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    let cases = vec![
        ("imported Int constructor", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_2").to_string(), true),
        ("imported Nat constructor", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_3").to_string(), true),
        ("actual int-div caller", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_4").to_string(), true),
        ("dependent Nat remainder constructor", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_18").to_string(), true),
        ("dependent Nat remainder retained local", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_19").to_string(), true),
        ("dependent Nat remainder wrong proof", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_20").to_string(), false),
        ("wrong payload identity", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_21").to_string(), false),
        ("false branch witness", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_5").to_string(), false),
        ("ordinary value is not evidence", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_6").to_string(), false),
        ("zero payload cannot borrow witness", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_7").to_string(), false),
        ("proof identity survives shadowing", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_8").to_string(), false),
        ("out of scope witness", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_9").to_string(), false),
        ("proof cannot be a runtime result", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_10").to_string(), false),
        ("custom defining refinement", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_11").to_string(), true),
        ("same name changed defining predicate", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_12").to_string(), false),
        ("custom proof with actual threshold", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_13").to_string(), true),
        ("ambient proof does not excuse wrong explicit evidence", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_22").to_string(), false),
        ("explicit evidence matches despite another witness", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_23").to_string(), true),
        ("local value alias retains actual identity", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_14").to_string(), true),
        ("expected Nat literal constructor", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_24").to_string(), true),
        ("literal zero still rejects witness for one", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_25").to_string(), false),
        ("constructor preserves payload effects", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_15").to_string(), true),
        ("constructor cannot erase payload effects", common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_16").to_string(), false),
    ];
    let mut requests = Vec::new();
    let mut oracle_errors = Vec::new();
    for (name, body, accepted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_refinement_constructors", "compiled_cinch_checks_explicit_refinement_proofs_and_payload_identity_17"), &[("_n_body", &(body).to_string())]);
        let actual = cinch::driver::check_sources(&source, "native-refinement-constructor-oracle.cinch");
        if actual.is_ok() != accepted { oracle_errors.push(format!("{name}: {}", actual.err().map_or("accepted".into(), |e| e.message))); }
        let element = "";
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":{},\"wanted\":{}}}", quote(name), quote(&source), quote(element), if accepted { 0 } else { 4 }));
    }
    assert!(oracle_errors.is_empty(), "Native oracle differences: {oracle_errors:#?}");
    std::fs::write(dir.join("cases.json"), format!("[{}]", requests.join(","))).unwrap();
    let exe = common::build(&dir, "Main.cinch", "refinement-constructors").expect("compile independent Cinch refinement constructor elaborator");
    let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "refinement-constructor-report.txt");
    assert_eq!(result.status.code(), Some(0), "project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    common::cleanup(&dir);
}
