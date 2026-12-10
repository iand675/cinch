//! The compiled Cinch frontend consumes real private defining templates.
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
fn private_refinements_keep_checked_bounds_without_exporting_names() {
    let source = common::project("refinement_closure_producer", &[
        ("A.cinch", "export bounded, widen, positive\ntype Window (lo: Int) (hi: Int) a = { x: a | lo <= x && x <= hi }\ntype Positive = { n: Nat | n > 0 }\nbounded: Window 0 10 Nat\nbounded = 1\nwiden: Window 2 8 Nat -> Window 0 10 Nat\nwiden n = n\npositive: Positive\npositive = 1\n"),
        ("Facade.cinch", "import A (bounded as one, widen as wide, positive as pos)\nexport one, wide, pos\n"),
        ("Main.cinch", "import Facade\nmain: Int\nmain = 0\n"),
    ]);
    common::check_library_fixture_native(&source, "Main.cinch").expect("produce native private contracts");
    let dir = common::project("refinement_closure_consumer", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RefinementClosure.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "private-refinements").expect("compile the actual Cinch consumer");
    manifest(&source, &dir);
    for (name, body, status, diagnostic) in [
        ("private bounded result projects", "probe: Nat\n  probe = one", 0, ""),
        ("private positive result projects", "probe: Nat\n  probe = pos", 0, ""),
        ("private bounds checked at call", "probe: Nat\n  probe = wide 5", 0, ""),
        ("private lower bound rejects argument", "bad: Nat\n  bad = wide 0", 4, "refinement predicate is not established"),
        ("private upper bound rejects argument", "bad: Nat\n  bad = wide 9", 4, "refinement predicate is not established"),
        ("private name stays hidden", "bad: Window 0 10 Nat\n  bad = 1", 4, "unknown type constructor"),
        ("private result cannot establish stronger bound", "bad: { n: Nat | n > 10 }\n  bad = one", 4, "does not flow to the target"),
    ] {
        std::fs::write(dir.join("source.cinch"), format!("import Facade (one, wide, pos)\n{body}\nmain: Int\nmain = 0\n")).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(status), "{name}: {report}\n{}", String::from_utf8_lossy(&output.stderr));
        if status == 0 { assert!(report.is_empty(), "{name}: {report}"); }
        else { assert!(report.contains(diagnostic) || (diagnostic == "refinement predicate is not established" && report.contains("does not flow to the target")), "{name}: {report}"); }
    }
    // Rehash a well-shaped but contradictory facade contract. Its own
    // canonical hash is valid; it must still agree with the defining A.
    let path = source.join("build/Facade.cinchif");
    let mut facade = Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    facade.exports.values.iter_mut().find(|v| v.name == "one").unwrap().resolved.as_mut().unwrap().nominals[0].refinement.as_mut().unwrap().predicate = "lo < x && x < hi".into();
    std::fs::write(&path, facade.to_json()).unwrap();
    manifest(&source, &dir);
    std::fs::write(dir.join("source.cinch"), "import Facade (one)\nprobe: Nat\nprobe = one\nmain: Int\nmain = 0\n").unwrap();
    let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "refinement-report.txt");
    assert_eq!(output.status.code(), Some(89), "contradictory defining payload must be refused by the interface loader: {report}");
    assert!(report.contains("conflicting defining nominal contracts: A.Window"), "{report}");
    common::cleanup(&source); common::cleanup(&dir);
}
