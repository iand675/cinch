//! Checked machine-value comparisons keep their carrier across defining interfaces.
mod common;
use cinch::interface::Iface;

/// Source obligations distinguish a scalar's mathematical reading from its runtime carrier.
fn character_cases() -> Vec<(&'static str, &'static str, i32)> {
    vec![
        ("character conversion keeps actual identity", common::cinch_corpus::source("interface_machine_contracts", "character_cases"), 0),
        ("character type supplies scalar bounds", common::cinch_corpus::source("interface_machine_contracts", "character_cases_2"), 0),
        ("character identity belongs to the actual input", common::cinch_corpus::source("interface_machine_contracts", "character_cases_8"), 4),
        ("scalar bounds cannot strengthen", common::cinch_corpus::source("interface_machine_contracts", "character_cases_3"), 4),
        ("converted scalar cannot exceed its bound", common::cinch_corpus::source("interface_machine_contracts", "character_cases_4"), 4),
        ("character remains a distinct runtime carrier", common::cinch_corpus::source("interface_machine_contracts", "character_cases_5"), 4),
        ("character has no numeric literal constructor", "bad: Char\n  bad = 955", 4),
        ("character arithmetic is not a runtime integer operation", common::cinch_corpus::source("interface_machine_contracts", "character_cases_6"), 4),
        ("floating proofs remain opaque", common::cinch_corpus::source("interface_machine_contracts", "character_cases_7"), 4),
    ]
}

/// Write a coherent interface set, optionally retaining the older display-only character contract encoding.
fn character_manifest(source: &std::path::Path, consumer: &std::path::Path, display_only: bool) {
    let mut interfaces = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(source.join("build")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|s| s == "cinchif") {
            let interface = Iface::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
            if interface.module != "Main" { interfaces.insert(interface.module.clone(), interface); }
        }
    }
    if display_only {
        for module in ["A", "Facade"] {
            let value = interfaces.get_mut(module).unwrap().exports.values.iter_mut()
                .find(|value| value.name == "codepoint").unwrap();
            assert!(value.total_body.is_none() && value.keyed_ordering.is_none(),
                "the display-only compatibility fixture has no executable body contract");
            value.resolved = None;
        }
        let defining_hash = interfaces["A"].iface_hash();
        for imported in &mut interfaces.get_mut("Facade").unwrap().imports {
            if imported.module == "A" { imported.iface_hash = defining_hash.clone(); }
        }
    }
    let directory = consumer.join(if display_only { "display-interfaces" } else { "resolved-interfaces" });
    std::fs::create_dir_all(&directory).unwrap();
    let mut rows = Vec::new();
    for (name, interface) in interfaces {
        let path = directory.join(format!("{name}.cinchif"));
        std::fs::write(&path, interface.to_json()).unwrap();
        rows.push(format!("[{},{},{}]", quote(&name), quote(&interface.iface_hash()), quote(&path.display().to_string())));
    }
    std::fs::write(consumer.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
}
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"'); out
}
fn producer_project() -> std::path::PathBuf {
    common::project("machine_contract_producer", &[
        ("A.cinch", common::cinch_corpus::source("interface_machine_contracts", "producer_project")),
        ("Facade.cinch", common::cinch_corpus::source("interface_machine_contracts", "producer_project_3")),
        ("Main.cinch", common::cinch_corpus::source("interface_machine_contracts", "producer_project_2")),
    ])
}
#[test]
fn checked_machine_comparisons_export_but_machine_arithmetic_stays_opaque() {
    let dir = producer_project();
    common::check(&dir, "Main.cinch").expect("emit the selected compiler's machine contracts");
    let read = |name: &str| common::project_interface(&dir, "Main.cinch", name);
    let a = read("A"); let facade = read("Facade");
    for (name, alias) in [("small", "narrow"), ("widen", "widen"), ("small-int", "narrow-int"), ("fixed", "fixed"), ("fixed-unsigned", "fixed-unsigned"), ("codepoint", "codepoint"), ("scalar-bound", "scalar-bound"), ("masked-value", "masked-value")] {
        let value = a.exports.values.iter().find(|v| v.name == name).unwrap().resolved.as_ref().expect(name);
        let exported = facade.exports.values.iter().find(|v| v.name == alias).unwrap().resolved.as_ref().expect(alias);
        assert_eq!(exported, value, "{name}: facade must keep defining carrier and predicates");
    }
    let masked = a.exports.values.iter().find(|value| value.name == "masked-value").unwrap()
        .resolved.as_ref().expect("inline primitive must retain its checked defining contract");
    if masked.scheme.contains("InRange") {
        assert!(masked.nominals.iter().any(|nominal| nominal.identity == "algebra/arithmetic.InRange" && nominal.refinement.is_some()),
            "a named primitive refinement needs its defining nominal identity");
    } else {
        assert!(masked.scheme.contains("9223372036854775807") && masked.scheme.contains("0 <="),
            "an expanded primitive refinement must retain its checked input bounds: {}", masked.scheme);
    }
    assert!(masked.scheme.contains("cinch-result: I64") && masked.scheme.contains("cinch-result <= mask"), "{}", masked.scheme);
    // Type-position arithmetic reads the checked scalar mathematically; these
    // two bodies are identities, not runtime additions. Real wrapping runtime
    // addition is checked independently by the consumer and execution below.
    assert!(a.exports.values.iter().find(|v| v.name == "mathematical-machine-predicate").unwrap().resolved.is_some());
    assert!(a.exports.values.iter().find(|v| v.name == "mathematical-character-predicate").unwrap().resolved.is_some());
    for (module, name) in [("data/nat", "nat-to-i64"), ("data/nat", "nat-from-i64"), ("data/int", "int-to-i64")] {
        let iface = read(module);
        let value = iface.exports.values.iter().find(|v| v.name == name).unwrap().resolved.as_ref().expect(name);
        assert!(value.scheme.contains(" => ") && value.scheme.contains("cinch-result ==") && value.scheme.contains("I64"), "{module}.{name}: {}", value.scheme);
        assert_eq!(Iface::from_json(&iface.to_json()).unwrap(), iface);
    }
    let character = a.exports.values.iter().find(|v| v.name == "codepoint").unwrap().resolved.as_ref().unwrap();
    assert!(character.scheme.contains("Char") && character.scheme.contains("U32")
        && character.scheme.contains("==") && character.scheme.contains("1114111"), "{}", character.scheme);
    common::cleanup(&dir);
}
#[test]
fn compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers() {
    let source = producer_project();
    common::check_library_fixture_native(&source, "Main.cinch")
        .expect("emit Native machine contracts for the Cinch consumer");
    let dir = common::project("machine_contract_consumer", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.ImportedPreconditions.cinch")),
    ]);
    let mut rows = Vec::new();
    for entry in std::fs::read_dir(source.join("build")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|s| s == "cinchif") {
            let iface = Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if iface.module != "Main" {
                rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
            }
        }
    }
    rows.sort(); std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    let exe = common::build(&dir, "Main.cinch", "machine-contracts").expect("build actual Cinch interface consumer");
    for (name, body, status) in [
        ("checked Nat narrowing", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers"), 0),
        ("narrowing needs upper bound", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_2"), 4),
        ("bound belongs to actual argument", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_11"), 4),
        ("checked result keeps actual Nat", "safe: (n <= 9223372036854775807) => (n: Nat) -> { out: I64 | out == n }\n  safe n = narrow n", 0),
        ("checked conversion round trip", "safe: (n <= 9223372036854775807) => (n: Nat) -> Nat\n  safe n = let small = narrow n in widen small", 0),
        ("signed narrowing checks both bounds", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_3"), 0),
        ("signed narrowing needs lower bound", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_4"), 4),
        ("declared signed result", "safe: { out: I64 | out >= 0 }\n  safe = fixed", 0),
        ("declared unsigned result", "safe: { out: U64 | out >= 0 }\n  safe = fixed-unsigned", 0),
        ("scoped machine comparison", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_5"), 0),
        ("wrong machine identity", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_12"), 4),
        ("local ordering is opaque", "bad: (ordering: Ord I64) => I64 -> Nat\n  bad n = if n >= 0 then widen n else 0", 4),
        ("result cannot change carrier", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_13"), 4),
        ("primitive named refinement result", "safe: (0 <= mask) => (value: I64) -> (mask: I64) -> { out: I64 | 0 <= out && out <= mask }\n  safe value mask = masked-value value mask", 0),
        ("primitive input refinement required", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_14"), 4),
        ("mathematical machine predicate is portable", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_6"), 0),
        ("bounded mathematical increment narrows exactly", "safe: (n < 9223372036854775807) => (n: Nat) -> { out: I64 | out == n + 1 }\n  safe n = narrow (nat-add n 1)", 0),
        ("wrapping increment has no exact mathematical result", common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_7"), 4),
        ("wrapping boundary cannot acquire an impossible exact result", "bad: { out: I64 | out == 9223372036854775808 }\n  bad = wrapping-increment 9223372036854775807", 4),
    ] {
        let input = common::cinch_corpus::fill(&common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_8"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &input).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "imported-report.txt");
        assert_eq!(result.status.code(), Some(status), "{name}; project {}\n{input}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
        println!("checked machine contract case passed: {name}");
    }
    // Repeated machine-valued strict lets must not change the dependent
    // telescope or the arithmetic facts used by a later bounded call.
    // This isolates the call shape used by the unrolled ChaCha stages.
    let mut forwarding = String::from(
        "need: (n + 16 <= cap, 0 <= offset, offset <= limit) => (cap: Nat) -> (n: Nat) -> (limit: { value: I64 | value == n }) -> (offset: I64) -> U128 -> Unit\nneed cap n limit offset word = ()\nforward: (n + 16 <= cap, 0 <= offset, offset <= limit) => (cap: Nat) -> (n: Nat) -> (limit: { value: I64 | value == n }) -> (offset: I64) -> U128 -> Unit\nforward cap n limit offset word =\n",
    );
    for _ in 0..128 {
        forwarding.push_str("    let word = word in\n");
    }
    forwarding.push_str(common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_9"));
    std::fs::write(dir.join("source.cinch"), &forwarding).unwrap();
    let forwarded = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "imported-report.txt");
    assert_eq!(forwarded.status.code(), Some(0),
        "dependent call after machine shadowing; project {}\n{report}\n{}",
        dir.display(), String::from_utf8_lossy(&forwarded.stderr));
    for display_only in [false, true] {
        character_manifest(&source, &dir, display_only);
        for (name, body, status) in character_cases() {
            let indented = format!("  {body}");
            let documented = indented.lines().map(|line| {
                if line.contains(" :: ") {
                    let indentation = &line[..line.len() - line.trim_start().len()];
                    format!("{indentation}-- | Check this character proof obligation without changing runtime carriers.\n{line}")
                } else { line.to_string() }
            }).collect::<Vec<_>>().join("\n");
            let input = common::cinch_corpus::fill(&common::cinch_corpus::source("interface_machine_contracts", "compiled_cinch_consumer_rechecks_conversion_bounds_and_result_carriers_10"), &[("_n_documented", &(documented).to_string())]);
            std::fs::write(dir.join("source.cinch"), &input).unwrap();
            let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
            let report = common::read_output(&dir, "imported-report.txt");
            assert_eq!(result.status.code(), Some(status), "{name}, display_only={display_only}; project {}\n{input}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
            if status == 0 { assert!(report.is_empty(), "{name}: {report}"); }
            println!("checked character contract case passed: {name}, display_only={display_only}");
        }
    }
    common::cleanup(&source); common::cleanup(&dir);
}

/// Actual imported runtime addition wraps; its logical scalar reading does not.
#[test]
fn imported_machine_increment_wraps_at_signed_boundary() {
    let dir = producer_project();
    std::fs::write(dir.join("Main.cinch"), common::cinch_corpus::source("interface_machine_contracts", "imported_machine_increment_wraps_at_signed_boundary")).unwrap();
    assert_eq!(common::run(&dir, "Main.cinch"), 0, "actual I64 addition must wrap at its signed boundary");
    common::cleanup(&dir);
}

/// Imported scalar conversion preserves literal values, Unicode boundaries and inverse rejection behavior.
#[test]
fn imported_character_conversion_runs_with_exact_scalar_results() {
    let dir = common::project("character_contract_runtime", &[
        ("Main.cinch", include_str!("../../compiler/programs/Run.CharConversion.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "character-contracts").expect("build actual character conversions");
    let result = std::process::Command::new(exe).env("CINCH_LEAK_CHECK", "1").output().unwrap();
    assert_eq!(result.status.code(), Some(0), "{}", String::from_utf8_lossy(&result.stderr));
    common::cleanup(&dir);
}
