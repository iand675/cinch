//! The compiled Cinch checker consumes checked anonymous contracts.
mod common;
use cinch::interface::Iface;
const DEFINITION: &str = "import algebra/arithmetic (NonZero)\nexport bounded, under, identity, positive, require-positive, below-zero, argument-only, collide, by-positive, fixed\nbounded: (limit: Nat) -> { out: Nat | out <= limit } \nbounded limit = (0: Nat)\nunder: (limit: Nat) -> { out: Nat | limit >= out } \nunder limit = (0: Nat)\nidentity: (x: Nat) -> { out: Nat | out == x } \nidentity x = x\npositive: { n: Nat | NonZero n }\npositive = (1: Nat)\nrequire-positive: { n: Nat | n > 0 } -> Nat\nrequire-positive n = n\nbelow-zero: { n: Int | n < 0 }\nbelow-zero = (-1: Int)\nargument-only: (limit: Nat) -> { out: Nat | limit >= 0 }\nargument-only limit = (0: Nat)\ncollide: (cinch-result: Nat) -> { out: Nat | out == cinch-result } \ncollide cinch-result = cinch-result\nby-positive: (d: NonZero Nat) -> { r: Nat | r < d } \nby-positive d = (0: Nat)\nfixed: { n: I64 | n >= 0 }\nfixed = (1: I64)\n";
const FACADE: &str = "import A (bounded as bound, under, identity, positive as pos, require-positive as need, below-zero, argument-only, collide, by-positive, fixed)\nexport bound, under, identity, pos, need, below-zero, argument-only, collide, by-positive, fixed\n";
fn producer() -> std::path::PathBuf {
    let dir = common::project("anonymous_contract_producer", &[
        ("A.cinch", DEFINITION), ("Facade.cinch", FACADE),
        ("Main.cinch", "import Facade\nimport data/bytes\nmain: Int\nmain = 0\n"),
    ]);
    common::check_library_fixture_native(&dir, "Main.cinch").expect("check real anonymous refinement definitions");
    dir
}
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
fn imported_anonymous_results_and_arguments_keep_their_meaning() {
    let source = producer();
    let dir = common::project("anonymous_contract_consumer", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RefinementClosure.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "anonymous-contracts").expect("compile the Cinch interface consumer");
    manifest(&source, &dir);
    for (name, body, status) in [
        ("result names argument", "probe: { r: Nat | r <= 3 }\n  probe = bound 3", 0),
        ("argument appears before result", "probe: { r: Nat | r <= 4 }\n  probe = under 4", 0),
        ("result equality uses actual argument", "probe: { r: Nat | r == 9 }\n  probe = identity 9", 0),
        ("fresh result avoids argument collision", "probe: { r: Nat | r == 5 }\n  probe = collide 5", 0),
        ("bare structural result needs projection", "probe: Nat\n  probe = pos", 4),
        ("explicit projection preserves the carrier", "probe: Nat\n  probe = unrefine pos", 0),
        ("anonymous parameter accepts proven value", "probe: Nat\n  probe = need 2", 0),
        ("anonymous parameter rejects zero", "bad: Nat\n  bad = need 0", 4),
        ("negative mathematical result", "probe: { r: Int | r < 0 }\n  probe = below-zero", 0),
        ("argument-only condition keeps result independent", "probe: Nat\n  probe = argument-only 0", 0),
        ("exported bound cannot strengthen", "bad: { r: Nat | r < 3 }\n  bad = bound 3", 4),
        ("equality cannot change argument identity", "bad: { r: Nat | r == 8 }\n  bad = identity 9", 4),
        ("negative bound cannot hold of Nat", "bad: { r: Nat | r < 0 }\n  bad = bound 0", 4),
        ("positive result cannot prove stronger bound", "bad: { r: Nat | r > 10 }\n  bad = unrefine pos", 4),
        ("result names refined argument carrier", "probe: { r: Nat | r < 3 }\n  probe = by-positive 3", 0),
        ("refined argument still rejects zero", "bad: Nat\n  bad = by-positive 0", 4),
        ("real remainder retains result bound", "probe: { r: Nat | r < 3 }\n  probe = nat-rem 7 3", 0),
        ("real remainder rejects zero divisor", "bad: Nat\n  bad = nat-rem 7 0", 4),
    ] {
        std::fs::write(dir.join("source.cinch"), format!("import Facade (bound, under, identity, pos, need, below-zero, argument-only, collide, by-positive)\nimport data/nat (nat-rem)\n{body}\nmain: Int\nmain = 0\n")).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(status), "{name}: {report}\n{}", String::from_utf8_lossy(&output.stderr));
        if status == 0 { assert!(report.is_empty(), "{name}: {report}"); }
        else {
            let found = if name == "bare structural result needs projection" {
                report.contains("type mismatch")
            } else {
                report.contains("refinement predicate is not established")
                    || report.contains("source refinement does not flow to the target")
            };
            assert!(found, "{name}: {report}");
        }
        eprintln!("anonymous contract case passed: {name}");
    }
    common::cleanup(&source); common::cleanup(&dir);
}
