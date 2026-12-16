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
fn compiled_cinch_selects_checked_conditional_methods_with_call_proofs() {
    let dir = common::project("conditional_method_consumer", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.ConditionalMethods.cinch")),
    ]);

    let (_, interfaces) = cinch::driver::check_sources_ifaces(common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs"), "conditional-method-base.cinch").unwrap();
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
        ("guarded Nat predecessor", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_2").to_string(), true),
        ("missing Nat subtraction precondition", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_3").to_string(), false),
        ("literal valid subtraction", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_17").to_string(), true),
        ("literal underflow refused", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_18").to_string(), false),
        ("zero exact subtraction", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_19").to_string(), true),
        ("wrong branch cannot discharge", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_4").to_string(), false),
        ("two runtime arguments with ordering", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_20").to_string(), true),
        ("lexical unrestricted dictionary wins", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_5").to_string(), true),
        ("conditional dictionary cannot escape", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_6").to_string(), false),
        ("conditional partial application cannot erase guard", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_21").to_string(), false),
        ("shadowed value cannot borrow ordering", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_7").to_string(), false),
        ("conditional call preserves effects", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_8").to_string(), true),
        ("conditional call cannot erase effects", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_9").to_string(), false),
        ("ordinary Int subtraction stays unrestricted", common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_10").to_string(), true),
    ];
    let mut requests = Vec::new();
    let mut oracle_errors = Vec::new();
    for (name, body, accepted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_11"), &[("_n_body", &(body).to_string())]);
        let actual = cinch::driver::check_sources(&source, "native-conditional-method-oracle.cinch");
        if actual.is_ok() != accepted { oracle_errors.push(format!("{name}: {}", actual.err().map_or("accepted".into(), |e| e.message))); }
        let element = "";
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":{},\"wanted\":{}}}", quote(name), quote(&source), quote(element), if accepted { 0 } else { 4 }));
    }

    // Imported user classes exercise canonical checked heads independently
    // of the built-in Sub spelling. Private measures retain declarations and
    // bodies while granting no public source name.
    let difference = common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_12");
    let stronger = difference.replace("y <= x", "y + 1 <= x");
    let measured = common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_13");
    for (variant, library) in [("custom", difference), ("stronger", stronger.as_str()), ("measure", measured)] {
        let (_, variants) = cinch::driver::check_sources_ifaces(&common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_14"), &[("_n_library", &(library).to_string())]), "conditional-variant-provider.cinch").unwrap();
        let folder = dir.join(variant); std::fs::create_dir_all(&folder).unwrap();
        let mut entries = Vec::new();
        for iface in variants.iter().filter(|iface| iface.module != "Main") {
            let path = folder.join(format!("{}.cinchif", iface.module)); std::fs::write(&path, iface.to_json()).unwrap();
            entries.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
        }
        entries.sort();
        std::fs::write(dir.join(format!("{variant}-interfaces.json")), format!("{{\"schema\":1,\"interfaces\":[{}]}}", entries.join(","))).unwrap();
    }
    for (name, variant, library, body, accepted) in [
        ("own declaring class and slot", "custom", difference, common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_22"), true),
        ("same slot stronger actual precondition", "stronger", stronger.as_str(), common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_23"), false),
        ("own class guarded arguments", "custom", difference, common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_15"), true),
        ("private measure declaration closure", "measure", measured, common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_24"), true),
        ("private measure cannot become source name", "measure", measured, common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_25"), false),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_conditional_methods", "compiled_cinch_selects_checked_conditional_methods_with_call_proofs_16"), &[("_n_body", &(body).to_string())]);
        let actual = cinch::driver::check_sources(&format!("{library}\n{source}"), "native-conditional-variant-oracle.cinch");
        if actual.is_ok() != accepted { oracle_errors.push(format!("{name}: {}", actual.err().map_or("accepted".into(), |e| e.message))); }
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":{},\"wanted\":{}}}", quote(name), quote(&source), quote(variant), if accepted { 0 } else { 4 }));
    }
    assert!(oracle_errors.is_empty(), "Native oracle differences: {oracle_errors:#?}");
    std::fs::write(dir.join("cases.json"), format!("[{}]", requests.join(","))).unwrap();
    let exe = common::build(&dir, "Main.cinch", "conditional-methods").expect("compile independent Cinch refinement constructor elaborator");
    let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "conditional-method-report.txt");
    assert_eq!(result.status.code(), Some(0), "project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    common::cleanup(&dir);
}
