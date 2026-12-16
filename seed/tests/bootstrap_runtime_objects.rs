//! The Cinch emitter consumes checked library objects whose blocks describe themselves.
mod common;
use std::process::Command;

fn quote(s: &str) -> String {
    let mut text = String::from("\"");
    for c in s.chars() {
        match c { '"' => text.push_str("\\\""), '\\' => text.push_str("\\\\"), c => text.push(c) }
    }
    text.push('"'); text
}

#[test]
fn cinch_calls_actual_library_objects_with_checked_layout_authority() {
    let provider = common::project("object_library", &[("Library.cinch", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority"))]);
    let profile = cinch::core::TargetProfile { rc_debug: true, ..cinch::core::TargetProfile::native() };
    let object = provider.join("provider.o");
    std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn({
        let input = provider.join("Library.cinch"); let object = object.clone(); let profile = profile.clone();
        move || {
            let roots = cinch::specialize::parse_object_roots(r#"{"schema":1,"units":[{"symbol":"Library.raw-compare","classes":""},{"symbol":"Library.identity","classes":"R"},{"symbol":"Library.identity","classes":"O"},{"symbol":"Library.identity","classes":"T"}],"dictionaries":[{"symbol":"Library.PolyInt","classes":""}],"methods":[{"class":"Library.Poly","slot":0,"own":"R"},{"class":"Library.Poly","slot":0,"own":"O"},{"class":"Library.Poly","slot":0,"own":"T"}]}"#).unwrap();
            let opts = cinch::driver::DriverOptions { object_roots: roots, ..Default::default() };
            cinch::driver::driver_with_profile_opts(cinch::driver::Mode::EmitObject, cinch::driver::StageMode::Refresh, &input, Some(&object), &profile, &opts).unwrap()
        }
    }).unwrap().join().unwrap();
    let dir = common::project("runtime_objects", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/runtime-ir.cinch", include_str!("../../compiler/cinch/runtime-ir.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RuntimeObject.cinch")),
    ]);
    let metadata = common::editable_object_fixture(&object, &provider.join("build"));
    let mut rows = Vec::new();
    for e in std::fs::read_dir(provider.join("build")).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_some_and(|e| e == "cinchif") {
            let iface = cinch::interface::Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
        }
    }
    rows.sort();
    std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    std::fs::copy(&object, dir.join("provider.o")).unwrap();
    std::fs::write(dir.join("provider.abi.json"), &metadata).unwrap();
    std::fs::write(dir.join("target.txt"), &profile.triple).unwrap();
    let compiler = common::build(&dir, "Main.cinch", "runtime-object-emitter").expect("build actual Cinch object consumer");
    // Keep proof-bearing machine branches allocation-equivalent to a
    // direct foreign comparison, using the actual checked object provider.
    let machine_cost = |step: &str| common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_2"), &[("step", &(step).to_string())]);
    let machine_cost_inputs = [
        "if eq64 d 0 then 0 else n",
        "if d == 0 then 0 else keep n d",
        "case d == 0 of\n    True -> 0\n    False -> keep n d",
        "case d of\n    0 -> 0\n    _ -> keep n d",
    ].map(machine_cost);
    let cases = [
        ("raw", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_3"), 227),
        ("closure", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_4"), 229),
        ("owned-result", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_5"), 231),
        ("partial-owned", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_6"), 233),
        ("combined-table", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_7"), 235),
        ("process-arguments", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_8"), 239),
        ("polymorphic-function", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_9"), 241),
        ("method-families", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_10"), 243),
        ("string-literal", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_11"), 245),
        ("empty-string", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_12"), 247),
        ("literal-string-equality", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_13"), 199),
        ("char-pattern", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_14"), 249),
        ("machine-pattern", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_15"), 251),
        ("string-pattern", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_16"), 253),
        ("conditional-slot", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_17"), 225),
        ("intrinsic-export", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_18"), 223),
        ("float-decimal", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_19"), 217),
        ("float-negative-zero", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_20"), 219),
        ("float-first-class", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_21"), 221),
        ("returned-function", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_22"), 237),
        ("symbol-word-abi", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_23"), 201),
        ("symbol-raw-specialization", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_24"), 203),
        ("symbol-first-class-and-field", common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_25"), 205),
        ("machine-evidence-plain", machine_cost_inputs[0].as_str(), 0),
        ("machine-evidence-if", machine_cost_inputs[1].as_str(), 0),
        ("machine-evidence-bool", machine_cost_inputs[2].as_str(), 0),
        ("machine-evidence-literal", machine_cost_inputs[3].as_str(), 0),
    ];
    for (i, (_, source, _)) in cases.iter().enumerate() { std::fs::write(dir.join(format!("input-{i}.source")), source).unwrap(); }
    std::fs::write(dir.join("batch.count"), vec![b'x'; cases.len()]).unwrap();
    let emitted = Command::new(&compiler).current_dir(&dir).env("CINCH_HEAP_LIMIT", "2G").output().unwrap();
    assert!(emitted.status.success(), "project {}\n{}\n{}", dir.display(), common::read_output(&dir,"admission.diagnostics"), String::from_utf8_lossy(&emitted.stderr));
    let runtime = common::host_runtime_archive();
    let mut machine_cost_baseline = None;
    for (i, (name, _, code)) in cases.iter().enumerate() {
        assert_eq!(common::read_output(&dir, &format!("output-{i}.status")), "0", "{name}: {}", common::read_output(&dir, &format!("output-{i}.diagnostics")));
        let ir = dir.join(format!("output-{i}.ll")); let exe = dir.join(format!("program-{i}"));
        // Blocks describe themselves: the consumer shares no layout table
        // with the provider object and registers none.
        let text = std::fs::read_to_string(&ir).unwrap();
        assert!(!text.contains("@cinch.typed.layouts") && !text.contains("cinch_layouts_register"), "{name}: a layout table was emitted");
        let link = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into())).arg(&ir).arg(&object).arg(&runtime).arg("-o").arg(&exe).output().unwrap();
        assert!(link.status.success(), "{name}: {}", String::from_utf8_lossy(&link.stderr));
        let mut command = Command::new(&exe);
        if *name == "process-arguments" { command.arg("argument with spaces"); }
        if name.starts_with("machine-evidence-") { command.env("CINCH_ALLOC_STATS", "1"); }
        let ran = command.env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").env("CINCH_HEAP_LIMIT", "32M").output().unwrap();
        assert_eq!(ran.status.code(), Some(*code), "{name}: {}", String::from_utf8_lossy(&ran.stderr));
        assert!(String::from_utf8_lossy(&ran.stderr).split_whitespace().any(|s| s == "leaked=0"));
        if name.starts_with("machine-evidence-") {
            let stderr = String::from_utf8_lossy(&ran.stderr);
            let stats = stderr.lines().find(|line| line.starts_with("cinch-alloc:")).expect("allocation counters");
            let blocks: u64 = stats.split_whitespace().find_map(|part| part.strip_prefix("blocks=")).unwrap().parse().unwrap();
            if *name == "machine-evidence-plain" {
                assert!(blocks < 100, "plain machine loop allocates per iteration: {blocks}");
                machine_cost_baseline = Some(blocks);
            } else {
                assert_eq!(Some(blocks), machine_cost_baseline, "{name}: evidence adds heap allocations");
            }
        }
        println!("object {name}: exit {code}; {}", String::from_utf8_lossy(&ran.stderr).trim());
    }
    // Input identity failures stop admission before any source program emits.
    std::fs::remove_file(dir.join("batch.count")).unwrap();
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_26")).unwrap();
    assert_eq!(Command::new(&compiler).current_dir(&dir).output().unwrap().status.code(), Some(5));
    assert!(common::read_output(&dir,"output.ll").is_empty());
    assert!(common::read_output(&dir,"output.diagnostics").contains("checked external variant is absent"));
    assert!(common::read_output(&dir,"output.diagnostics").contains(" [T]"));
    std::fs::write(dir.join("input.source"), cases[0].1).unwrap();
    // Change physical dictionary rows, preserving the independent checked
    // interface closure. Corrupting both would stop at interface admission
    // before exercising the conditional target/slot checks.
    let interface_start = metadata.find(",\"interfaces\":").unwrap();
    let (physical, interfaces) = metadata.split_at(interface_start);
    for changed in [
        physical.replace("\"methods\":[\"Library.GuardedNat.guarded\"]", "\"methods\":[\"Library.secret\"]"),
        physical.replace("\"class\":\"Library.Guarded\",\"context_arity\":0", "\"class\":\"Library.Poly\",\"context_arity\":0"),
        physical.replace("\"class\":\"Library.Guarded\",\"context_arity\":0", "\"class\":\"Library.Guarded\",\"context_arity\":1"),
    ] {
        let changed = format!("{changed}{interfaces}");
        assert_ne!(changed, metadata);
        std::fs::write(dir.join("provider.abi.json"), changed).unwrap();
        std::fs::write(dir.join("input.source"), cases.iter().find(|(name, _, _)| *name == "conditional-slot").unwrap().1).unwrap();
        assert_eq!(Command::new(&compiler).current_dir(&dir).output().unwrap().status.code(), Some(5));
        assert!(common::read_output(&dir,"output.ll").is_empty());
    }
    std::fs::write(dir.join("provider.abi.json"), &metadata).unwrap();
    std::fs::write(dir.join("input.source"), cases[0].1).unwrap();
    let wrong = metadata.replace("\"params\":[\"R\"],\"result\":\"R\",\"symbol\":\"Data.Bool.not\"", "\"params\":[\"O\"],\"result\":\"R\",\"symbol\":\"Data.Bool.not\"");
    assert_ne!(wrong, metadata);
    std::fs::write(dir.join("provider.abi.json"), wrong).unwrap();
    assert_eq!(Command::new(&compiler).current_dir(&dir).output().unwrap().status.code(), Some(5));
    assert!(common::read_output(&dir,"output.ll").is_empty());
    assert!(common::read_output(&dir,"output.diagnostics").contains("word ABI"));
    let wrong = metadata.replace("\"fields\":[\"O\",\"O\"],\"methods\":[\"Data.Int.Eq_Int.==\"", "\"fields\":[\"R\",\"O\"],\"methods\":[\"Data.Int.Eq_Int.==\"");
    assert_ne!(wrong, metadata);
    std::fs::write(dir.join("provider.abi.json"), wrong).unwrap();
    std::fs::write(dir.join("input.source"), cases[3].1).unwrap();
    assert_eq!(Command::new(&compiler).current_dir(&dir).output().unwrap().status.code(), Some(5));
    assert!(common::read_output(&dir,"output.ll").is_empty());
    assert!(common::read_output(&dir,"output.diagnostics").contains("factory word ABI"));
    std::fs::write(dir.join("provider.abi.json"), &metadata).unwrap();
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_27")).unwrap();
    assert_eq!(Command::new(&compiler).current_dir(&dir).output().unwrap().status.code(), Some(4));
    assert!(common::read_output(&dir,"output.ll").is_empty());
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_objects", "cinch_calls_actual_library_objects_with_checked_layout_authority_28")).unwrap();
    assert_eq!(Command::new(&compiler).current_dir(&dir).output().unwrap().status.code(), Some(4));
    assert!(common::read_output(&dir,"output.ll").is_empty());
    std::fs::write(dir.join("input.source"), cases[0].1).unwrap();
    let changed = metadata.replace(&format!("\"runtime_abi\":{}", cinch::interface::RUNTIME_ABI_VERSION), "\"runtime_abi\":999"); assert_ne!(changed, metadata);
    std::fs::write(dir.join("provider.abi.json"), changed).unwrap();
    assert_eq!(Command::new(&compiler).current_dir(&dir).output().unwrap().status.code(), Some(8));
    assert!(common::read_output(&dir,"admission.diagnostics").contains("ABI mismatch"));
    let changed = metadata.replace(&format!("\"target\":{}", quote(&profile.triple)), "\"target\":\"wrong-target\""); assert_ne!(changed, metadata);
    std::fs::write(dir.join("provider.abi.json"), changed).unwrap();
    assert_eq!(Command::new(&compiler).current_dir(&dir).output().unwrap().status.code(), Some(8));
    assert!(common::read_output(&dir,"admission.diagnostics").contains("ABI mismatch"));
    std::fs::write(dir.join("provider.abi.json"), &metadata).unwrap();
    let mut corrupt = std::fs::read(&object).unwrap(); corrupt.push(0); std::fs::write(dir.join("provider.o"), corrupt).unwrap();
    assert_eq!(Command::new(&compiler).current_dir(&dir).output().unwrap().status.code(), Some(8));
    assert!(common::read_output(&dir,"admission.diagnostics").contains("code identity mismatch"));
    common::cleanup(&provider); common::cleanup(&dir);
}
