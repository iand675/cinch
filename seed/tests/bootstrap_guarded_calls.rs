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
fn compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds() {
    let dir = common::project("guarded_call_consumer", &[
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

    let (_, interfaces) = cinch::driver::check_sources_ifaces(common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds"), "guarded-call-base.cinch").unwrap();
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
        ("observed byte size retains allocation proof", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_2").to_string(), true),
        ("observed byte size keeps proof after preceding writes", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_3").to_string(), true),
        ("observed byte size cannot justify the end index", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_4").to_string(), false),
        ("observed byte size cannot justify another buffer", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_5").to_string(), false),
        ("observed byte size cannot use the wrong range branch", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_6").to_string(), false),
        ("observed byte size cannot invent allocation slack", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_7").to_string(), false),
        ("computed-natural-conversion", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_8").to_string(), true),
        ("opaque-dependent-argument", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_9").to_string(), true),
        ("opaque-argument-has-no-positive-equation", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_10").to_string(), false),
        ("pure-refined-result", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_11").to_string(), true),
        ("guarded-refined-result", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_12").to_string(), true),
        ("missing-original-guard", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_13").to_string(), false),
        ("wrong-result-contract", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_14").to_string(), false),
        ("effectful-refined-result", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_15").to_string(), true),
        ("cannot-erase-effects", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_16").to_string(), false),
        ("bound-effectful-reference", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_17").to_string(), true),
        ("bound-effect-erasure", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_18").to_string(), false),
        ("refined-buffer-result", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_19").to_string(), true),
        ("refined-buffer-too-short", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_20").to_string(), false),
        ("separate-refined-effects", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_21").to_string(), false),
        ("same-bound-refined-effect", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_22").to_string(), true),
        ("character buffer keeps hypothesis-only width bounds", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_23").to_string(), true),
        ("character buffer cannot invent width space", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_24").to_string(), false),
        ("byte offset result equation", "offset: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> { r: Nat | r + extra + bytes-len x == bytes-len out }\n  offset extra x out = bytes-len out - (extra + bytes-len x)".to_string(), true),
        ("wrong byte offset result equation", "offset: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> { r: Nat | r + extra + bytes-len x == bytes-len out + 1 }\n  offset extra x out = bytes-len out - (extra + bytes-len x)".to_string(), false),
        ("raw byte copy inline", "copy: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  copy extra x out = copy-bytes-into out x (bytes-len out - (extra + bytes-len x)) 0 (bytes-len x)".to_string(), true),
        ("raw byte copy strict offset", "copy: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  copy extra x out = let offset = bytes-len out - (extra + bytes-len x) in copy-bytes-into out x offset 0 (bytes-len x)".to_string(), true),
        ("refined byte copy inline", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_42").to_string(), true),
        ("refined byte copy strict offset", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_43").to_string(), true),
        ("byte copy missing guard", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_44").to_string(), false),
        ("byte copy wrong offset", "copy: (extra + bytes-len x <= bytes-len out) => (extra: Nat) -> (x: Bytes) -> (out: Bytes) -> Unit\n  copy extra x out = let offset = bytes-len out - (extra + bytes-len x) + 1 in copy-bytes-into out x offset 0 (bytes-len x)".to_string(), false),
        ("function let cannot capture argument", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_25").to_string(), true),
        ("function let cannot repair wrong argument", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_26").to_string(), false),
        ("strict let retains guarded equation", "offset: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total }\n  offset total extra = let result = total - extra in result".to_string(), true),
        ("strict let cannot invent result equation", "bad: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total + 1 }\n  bad total extra = let result = total - extra in result".to_string(), false),
        ("actual subtraction result equation", "offset: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total }\n  offset total extra = total - extra".to_string(), true),
        ("wrong subtraction result equation", "bad: (extra <= total) => (total: Nat) -> (extra: Nat) -> { r: Nat | r + extra == total + 1 }\n  bad total extra = total - extra".to_string(), false),
        ("guarded branch keeps actual equation", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_45").to_string(), true),
        ("guarded body cannot excuse missing call proof", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_46").to_string(), false),
        ("guarded Nat predecessor", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_27").to_string(), true),
        ("missing Nat subtraction precondition", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_28").to_string(), false),
        ("literal valid subtraction", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_47").to_string(), true),
        ("literal underflow refused", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_48").to_string(), false),
        ("zero exact subtraction", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_49").to_string(), true),
        ("wrong branch cannot discharge", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_29").to_string(), false),
        ("two runtime arguments with ordering", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_50").to_string(), true),
        ("lexical unrestricted dictionary wins", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_30").to_string(), true),
        ("conditional dictionary cannot escape", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_31").to_string(), false),
        ("conditional partial application cannot erase guard", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_51").to_string(), false),
        ("shadowed value cannot borrow ordering", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_32").to_string(), false),
        ("conditional call preserves effects", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_33").to_string(), true),
        ("conditional call cannot erase effects", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_34").to_string(), false),
        ("ordinary Int subtraction stays unrestricted", common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_35").to_string(), true),
    ];
    let mut requests = Vec::new();
    let mut oracle_errors = Vec::new();
    for (name, body, accepted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_36"), &[("_n_body", &(body).to_string())]);
        let actual = cinch::driver::check_sources(&source, "native-guarded-call-oracle.cinch");
        if actual.is_ok() != accepted { oracle_errors.push(format!("{name}: {}", actual.err().map_or("accepted".into(), |e| e.message))); }
        let element = "";
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":{},\"wanted\":{}}}", quote(name), quote(&source), quote(element), if accepted { 0 } else { 4 }));
    }

    // Imported user classes exercise canonical checked heads independently
    // of the built-in Sub spelling. Private measures retain declarations and
    // bodies while granting no public source name.
    let difference = common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_37");
    let stronger = difference.replace("y <= x", "y + 1 <= x");
    let measured = common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_38");
    for (variant, library) in [("custom", difference), ("stronger", stronger.as_str()), ("measure", measured)] {
        let (_, variants) = cinch::driver::check_sources_ifaces(&common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_39"), &[("_n_library", &(library).to_string())]), "conditional-variant-provider.cinch").unwrap();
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
        ("own declaring class and slot", "custom", difference, common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_52"), true),
        ("same slot stronger actual precondition", "stronger", stronger.as_str(), common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_53"), false),
        ("own class guarded arguments", "custom", difference, common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_40"), true),
        ("private measure declaration closure", "measure", measured, common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_54"), true),
        ("private measure cannot become source name", "measure", measured, common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_55"), false),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_guarded_calls", "compiled_cinch_uses_actual_guarded_bodies_for_dependent_bounds_41"), &[("_n_body", &(body).to_string())]);
        let actual = cinch::driver::check_sources(&format!("{library}\n{source}"), "native-conditional-variant-oracle.cinch");
        if actual.is_ok() != accepted { oracle_errors.push(format!("{name}: {}", actual.err().map_or("accepted".into(), |e| e.message))); }
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":{},\"wanted\":{}}}", quote(name), quote(&source), quote(variant), if accepted { 0 } else { 4 }));
    }
    assert!(oracle_errors.is_empty(), "Native oracle differences: {oracle_errors:#?}");
    std::fs::write(dir.join("cases.json"), format!("[{}]", requests.join(","))).unwrap();
    let exe = common::build_executable(&dir, "Main.cinch", "guarded-calls").expect("compile independent Cinch refinement constructor elaborator");
    let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "guarded-call-report.txt");
    assert_eq!(result.status.code(), Some(0), "project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    common::cleanup(&dir);
}
