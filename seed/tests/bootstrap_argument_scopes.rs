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
fn compiled_cinch_keeps_argument_witness_scopes_and_effects() {
    let dir = common::project("argument_scope_consumer", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.GuardedCalls.cinch")),
    ]);

    let (_, interfaces) = cinch::driver::check_sources_ifaces(common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects"), "guarded-call-base.cinch").unwrap();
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
        ("builder write retains an exact branch bound among related facts", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_11"), true),
        ("byte write still rejects the end index", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_12"), false),
        ("bounded byte length in nested guarded subtraction", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_13"), true),
        ("bounded byte length with explicit sum binding", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_14"), true),
        ("bounded byte length in direct guarded subtraction", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_15"), true),
        ("bounded byte length does not prove reversed subtraction", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_16"), false),
        ("sum does not retain byte length upper bound", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_2"), false),
        ("nested remainder witnesses", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_3"), true),
        ("explicit remainder binding", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_4"), true),
        ("wrong remainder bound", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_5"), false),
        ("zero remainder divisor", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_6"), false),
        ("shadowed source name", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_7"), true),
        ("effectful function prefix", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_8"), true),
        ("cannot erase function effects", common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_9"), false),
    ];
    let mut requests = Vec::new();
    for (name, body, accepted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_argument_scopes", "compiled_cinch_keeps_argument_witness_scopes_and_effects_10"), &[("_n_body", &(body).to_string())]);
        let actual = cinch::driver::check_sources(&source, "native-argument-scope-oracle.cinch");
        assert_eq!(actual.is_ok(), accepted, "Native reference {name}: {actual:?}");
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":\"\",\"wanted\":{}}}", quote(name), quote(&source), if accepted { 0 } else { 4 }));
    }
    let base = std::fs::read(dir.join("interfaces.json")).unwrap();
    for name in ["custom", "stronger", "measure"] {
        std::fs::write(dir.join(format!("{name}-interfaces.json")), &base).unwrap();
    }
    std::fs::write(dir.join("cases.json"), format!("[{}]", requests.join(","))).unwrap();
    let exe = common::build_executable(&dir, "Main.cinch", "argument-scopes").expect("compile actual Cinch argument-scope checker");
    let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "guarded-call-report.txt");
    assert_eq!(result.status.code(), Some(0), "project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    common::cleanup(&dir);
}
