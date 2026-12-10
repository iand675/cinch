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
fn imported_conditions_use_actual_caller_arguments() {
    let source = common::project("condition_source", &[
        ("A.cinch", "pred: (n > 0) => (n: Nat) -> Nat\npred actual = actual - 1\nsignature Gate a\n  gate: a -> a\nkeep-with: forall a. (witness: Gate a, n > 0) => (n: Nat) -> a -> a\nkeep-with n value = value\ndifference: (left >= right) => (left: Nat) -> (right: Nat) -> Nat\ndifference a b = a - b\n"),
        ("Facade.cinch", "import A (pred as previous, difference, Gate, keep-with)\nexport previous, difference, Gate, keep-with\n"),
        ("Main.cinch", "import Facade\nmain: Int\nmain = 0\n"),
    ]);
    common::check_library_fixture_native(&source, "Main.cinch").expect("emit portable preconditions");
    let dir = common::project("condition_consumer", &[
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
    let exe = common::build_executable(&dir, "Main.cinch", "imported-preconditions").expect("build imported precondition consumer");
    let cases = [
        ("literal", "answer: Nat\n  answer = previous 1", 0),
        ("branch", "safe: Nat -> Nat\n  safe n = if n > 0 then previous n else 0", 0),
        ("forwarded condition", "safe: (x > 0) => (x: Nat) -> Nat\n  safe actual = previous actual", 0),
        ("two arguments", "answer: Nat\n  answer = difference 7 2", 0),
        ("partial application", "answer: Nat\n  answer = let partial = difference 7 in partial 2", 0),
        ("mixed contexts", "forward: forall a. (witness: Gate a) => a -> a\n  forward x = keep-with 1 x", 0),
        ("mixed contexts reject bad condition", "bad: forall a. (witness: Gate a) => a -> a\n  bad x = keep-with 0 x", 4),
        ("rejected literal", "bad: Nat\n  bad = previous 0", 4),
        ("ignored result", "bad: Nat\n  bad = let ignored = previous 0 in 0", 4),
        ("wrong argument", "bad: Nat -> Nat -> Nat\n  bad n m = if m > 0 then previous n else 0", 4),
        ("shadowed argument", "bad: Nat -> Nat\n  bad n = if n > 0 then (let n = (0: Nat) in previous n) else 0", 4),
        ("reversed arguments", "bad: Nat\n  bad = difference 2 7", 4),
        ("addition argument", "safe: Nat -> Nat\n  safe n = previous (n + 1)", 0),
        ("addition guard", "safe: Nat -> Nat\n  safe n = if n + 1 > 1 then previous n else 0", 0),
        ("multiplication argument", "safe: Nat -> Nat\n  safe n = previous (n * 2 + 1)", 0),
        ("insufficient arithmetic guard", "bad: Nat -> Nat\n  bad n = if n + 1 > 0 then previous n else 0", 4),
        ("integer subtraction argument", "step: (n > 0) => (n: Int) -> Int\n  step actual = actual - 1\n  safe: Int -> Int\n  safe n = if n > 1 then step (n - 1) else 0", 0),
        ("unsafe integer subtraction argument", "step: (n > 0) => (n: Int) -> Int\n  step actual = actual - 1\n  bad: Int -> Int\n  bad n = step (n - 1)", 4),
        ("shadowed comparison", "infix 3 >\n  (>): Nat -> Nat -> Bool\n  (>) x y = True\n  bad: Nat -> Nat\n  bad n = if n > 0 then previous n else 0", 4),
        ("lexical ordering dictionary is opaque", "bad: (ordering: Ord Nat) => Nat -> Nat\n  bad n = if n > 0 then previous n else 0", 4),
    ];
    for (name, body, wanted) in cases {
        let input = format!("import Facade (previous, difference, Gate, keep-with)\n{body}\nmain: Int\nmain = 0\n");
        std::fs::write(dir.join("source.cinch"), &input).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "imported-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{name}: {input}\n{report}\n{}", String::from_utf8_lossy(&output.stderr));
        if wanted == 4 { assert!(report.contains("precondition is not established"), "{name}: {report}"); }
    }
    // Imported method facts require the same checked body declarations in
    // the independent Core pass. Dropping that context must still refuse
    // the branch certificate; restoring it must accept the unchanged input.
    let branch = "import Facade (previous)\nsafe: Nat -> Nat\nsafe n = if n > 0 then previous n else 0\nmain: Int\nmain = 0\n";
    std::fs::write(dir.join("source.cinch"), branch).unwrap();
    for (mode, wanted) in [("drop", 94), ("", 0)] {
        std::fs::write(dir.join("body-context-mode.txt"), mode).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "imported-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "actual imported method context {mode:?}: {report}\n{}", String::from_utf8_lossy(&output.stderr));
        if wanted == 94 { assert!(report.contains("lost its Core evidence")); }
    }
    common::cleanup(&source); common::cleanup(&dir);
}
