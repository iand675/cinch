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

    let (_, interfaces) = cinch::driver::check_sources_ifaces("main: Int\nmain = 0\n", "conditional-method-base.cinch").unwrap();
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
        ("guarded Nat predecessor", "previous: Nat -> Nat\n  previous n = if n == 0 then 0 else n - 1".to_string(), true),
        ("missing Nat subtraction precondition", "bad: Nat -> Nat\n  bad n = n - 1".to_string(), false),
        ("literal valid subtraction", "value: Nat\n  value = 7 - 2".to_string(), true),
        ("literal underflow refused", "bad: Nat\n  bad = 1 - 2".to_string(), false),
        ("zero exact subtraction", "value: Nat\n  value = 0 - 0".to_string(), true),
        ("wrong branch cannot discharge", "bad: Nat -> Nat\n  bad n = if n == 0 then n - 1 else 0".to_string(), false),
        ("two runtime arguments with ordering", "difference: Nat -> Nat -> Nat\n  difference x y = if y <= x then x - y else 0".to_string(), true),
        ("lexical unrestricted dictionary wins", "generic: (sub: Sub Nat) => Nat -> Nat\n  generic n = n - 1".to_string(), true),
        ("conditional dictionary cannot escape", "generic: forall a. (sub: Sub a) => a -> a -> a\n  generic x y = x - y\n  bad: Nat -> Nat\n  bad n = if n == 0 then 0 else generic n 1".to_string(), false),
        ("conditional partial application cannot erase guard", "bad: Nat -> Nat\n  bad = (-) 3".to_string(), false),
        ("shadowed value cannot borrow ordering", "bad: Nat -> Nat\n  bad n = if n == 0 then 0 else let n = (0: Nat) in n - 1".to_string(), false),
        ("conditional call preserves effects", "previous: forall r. ( [IO r] Nat) -> [IO r] Nat\n  previous f = let n = f in if n == 0 then 0 else n - 1".to_string(), true),
        ("conditional call cannot erase effects", "bad: forall r. ( [IO r] Nat) -> Unit -> Nat\n  bad f u = let n = f u in if n == 0 then 0 else n - 1".to_string(), false),
        ("ordinary Int subtraction stays unrestricted", "previous: Int -> Int\n  previous n = n - 1".to_string(), true),
    ];
    let mut requests = Vec::new();
    let mut oracle_errors = Vec::new();
    for (name, body, accepted) in cases {
        let source = format!("{body}\nmain: Int\nmain = 0\n");
        let actual = cinch::driver::check_sources(&source, "native-conditional-method-oracle.cinch");
        if actual.is_ok() != accepted { oracle_errors.push(format!("{name}: {}", actual.err().map_or("accepted".into(), |e| e.message))); }
        let element = "";
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":{},\"wanted\":{}}}", quote(name), quote(&source), quote(element), if accepted { 0 } else { 4 }));
    }

    // Imported user classes exercise canonical checked heads independently
    // of the built-in Sub spelling. Private measures retain declarations and
    // bodies while granting no public source name.
    let difference = "export Difference, subtract\nsignature Difference a\n  subtract: a -> a -> a\ninstance Difference_Nat: Difference Nat\n  subtract: (y <= x) => (x: Nat) -> (y: Nat) -> Nat\n  subtract x y = x\n";
    let stronger = difference.replace("y <= x", "y + 1 <= x");
    let measured = "export Use, use\nsize: Nat -> Nat\nsize n = n\nsignature Use a\n  use: a -> a\ninstance Use_Nat: Use Nat\n  use: (size x > 0) => (x: Nat) -> Nat\n  use x = x\n";
    for (variant, library) in [("custom", difference), ("stronger", stronger.as_str()), ("measure", measured)] {
        let (_, variants) = cinch::driver::check_sources_ifaces(&format!("{library}\n  import A\n  main: Int\n  main = 0\n"), "conditional-variant-provider.cinch").unwrap();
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
        ("own declaring class and slot", "custom", difference, "value: Nat\n  value = subtract 0 0", true),
        ("same slot stronger actual precondition", "stronger", stronger.as_str(), "bad: Nat\n  bad = subtract 0 0", false),
        ("own class guarded arguments", "custom", difference, "previous: Nat -> Nat\n  previous n = if n == 0 then 0 else subtract n 1", true),
        ("private measure declaration closure", "measure", measured, "value: Int\n  value = 0", true),
        ("private measure cannot become source name", "measure", measured, "bad: Nat\n  bad = size 1", false),
    ] {
        let source = format!("import A\n{body}\nmain: Int\nmain = 0\n");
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
