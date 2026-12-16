//! Real dictionary constructor contracts and capture-avoiding specialization.
mod common;
#[test]
fn instance_contracts_recheck_slots_captures_and_method_specialization() {
    let dir = common::project("source_instance_contracts", &[
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/instance.cinch", include_str!("../../compiler/cinch/instance.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.InstanceContracts.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "instance-contracts").expect("build typed source dictionary contracts");
    for size in [0, 1, 17, 129, 4096] {
        std::fs::write(dir.join("nonce.txt"), vec![b'x'; size]).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(result.status.code(), Some(0), "instance contract group at nonce {size}; project {}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    }
    common::cleanup(&dir);
}

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
            c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"'); out
}
#[test]
fn source_instances_build_checked_dictionaries_from_defining_class_interfaces() {
    use cinch::interface::Iface;
    let producer = common::project("source_instance_classes", &[
        ("A.cinch", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces")),
        ("Facade.cinch", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_27")),
        ("Main.cinch", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_2")),
    ]);
    common::check_library_fixture_native(&producer, "Main.cinch").expect("produce actual defining class contracts");
    let dir = common::project("source_instance_consumer", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceInstances.cinch")),
    ]);
    let mut rows = Vec::new();
    for entry in std::fs::read_dir(producer.join("build")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|s| s == "cinchif") {
            let iface = Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if iface.module != "Main" {
                rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
            }
        }
    }
    rows.sort(); std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    let exe = common::build(&dir, "Main.cinch", "source-instances").expect("build actual Cinch source dictionary elaborator");
    for (name, body, wanted) in [
        ("imported class without source instance", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_3"), 0),
        ("renamed imported class with method context", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_28"), 0),
        ("inferred higher kind imported class", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_4"), 0),
        ("inferred constructor only from dictionary", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_5"), 0),
        ("inferred binary constructor", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_6"), 0),
        ("explicit proper kind is authoritative", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_7"), 4),
        ("inconsistent inferred constructor arity", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_8"), 4),
        ("dictionary kind contradicts application", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_9"), 4),
        ("higher kind imported class without instance", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_10"), 0),
        ("monomorphic dictionary and method call", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_11"), 0),
        ("nested preconditions retain an instance", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_12"), 0),
        ("nested preconditions reject a missing instance", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_13"), 4),
        ("machine carrier specialization", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_14"), 0),
        ("plain instance explicit value", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_15"), 0),
        ("ordinary value cannot supply a dictionary", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_16"), 4),
        ("plain instance excluded from search", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_17"), 4),
        ("slots follow declaration order", "instance PairInt: Pair Int where\\n    a-last ignored x = x\\n    z-first x = x", 0),
        ("method local quantifier and context", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_18"), 0),
        ("method annotation alpha rename", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_19"), 0),
        ("higher kind class parameter", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_20"), 0),
        ("factory context captured by field", "instance EchoList a: (element: Echo a) => Echo (List a)\n    echo xs = case xs of\n      Nil -> Nil\n      Cons x rest -> Cons (echo x) rest", 0),
        ("generic factory selected with context", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_21"), 0),
        ("dependent method argument", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_22"), 0),
        ("value method", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_23"), 0),
        ("missing method", "instance PairInt: Pair Int where\\n    z-first x = x", 4),
        ("extra method", "instance EchoInt: Echo Int where\\n    echo x = x\\n    extra x = x", 4),
        ("wrong method body", "instance EchoInt: Echo Int where\\n    echo x = True", 4),
        ("wrong generic method body", "instance EchoList a: Echo (List a) where\\n    echo xs = Cons True Nil", 4),
        ("wrong annotation", common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_24"), 4),
        ("overlapping implicit instances", "instance First: Echo Int where\\n    echo x = x\\n  implicit instance Second: Echo Int where\\n    echo x = x", 4),
        ("nonclass target", "instance Bad: Int where\\n    echo x = x", 4),
        ("dictionary cannot also be defined", "instance EchoInt: Echo Int where\\n    echo x = x\\n  EchoInt = 0", 4),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_25"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-instance-report.txt");
        assert_eq!(result.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
        if name == "nested preconditions reject a missing instance" {
            assert!(report.contains("no instance for Echo Int"), "{name}: {report}");
        }
        println!("source dictionary case passed: {name}");
    }
    let actual_json = common::cinch_corpus::source("bootstrap_source_instances", "source_instances_build_checked_dictionaries_from_defining_class_interfaces_26");
    std::fs::write(dir.join("source.cinch"), actual_json).unwrap();
    let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    assert_eq!(result.status.code(), Some(0), "actual Text.Json source instance; project {}\n{}\n{}", dir.display(), common::read_output(&dir, "source-instance-report.txt"), String::from_utf8_lossy(&result.stderr));
    println!("actual Text.Json source dictionary passed");
    common::cleanup(&producer); common::cleanup(&dir);
}

#[test]
fn source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts() {
    use cinch::interface::Iface;
    let dir = common::project("source_class_defaults", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/export.cinch", include_str!("../../compiler/cinch/export.cinch")),
        ("cinch/export-nominal.cinch", include_str!("../../compiler/cinch/export-nominal.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.ClassDefaults.cinch")),
    ]);
    std::fs::write(dir.join("interfaces.json"), "{\"schema\":1,\"interfaces\":[]}").unwrap();
    let exe = common::build(&dir, "Main.cinch", "class-default-checker").expect("build actual Cinch class-default checker/writer");
    let owner = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_6");
    let inherited = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_7");
    let overridden = inherited.replace("    size x = x\n", "    size x = x\n    twice x = 7\n");
    let unused = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_8");
    let mut default_id = None;
    for (name, source, wanted) in [
        ("inherited default", format!("{owner}{inherited}"), 0),
        ("explicit override", format!("{owner}{overridden}"), 0),
        ("unused valid default", format!("{owner}{unused}"), 0),
        ("owner private helper wins over caller helper", format!("{owner}{}", inherited.replace("  answer:", common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_9"))), 0),
        ("changed default", format!("{}{inherited}", owner.replace("helper (size x)", "helper (size x) + 0")), 0),
        ("comment and span changes preserve default", format!("\n-- shifted source\n{}{inherited}", owner.replace("    twice x =", "    -- default implementation\n    twice x =")), 0),
        ("unused bad default", format!("{}{unused}", owner.replace("helper (size x)", "helper x")), 4),
        ("overrides cannot hide a bad default", format!("{}{overridden}", owner.replace("helper (size x)", "helper x")), 4),
        ("undeclared default", format!("{}{unused}", owner.replace("    twice x =", "    thrice x = 3\n    twice x =")), 4),
        ("missing nondefault method", format!("{owner}{}", inherited.replace("    size x = x\n", "    twice x = 7\n")), 4),
        ("bad override", format!("{owner}{}", overridden.replace("    twice x = 7", "    twice x = True")), 4),
        ("default helper stays private", format!("{owner}{}", inherited.replace("  answer = twice 21", "  answer = helper 21")), 4),
        (common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_10"), common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_11").into(), 0),
        ("method local parameter annotation in inherited default", common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_12").into(), 0),
        ("term and type names stay separate in inherited annotations", common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_13").into(), 0),
        ("nullary default field", common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_14").into(), 0),
    ] {
        let native = cinch::driver::check_sources_ifaces(&source, "class-default-oracle.cinch");
        assert_eq!(native.is_ok(), wanted == 0, "Native oracle {name}: {native:?}\n{source}");
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "class-default-report.txt");
        assert_eq!(result.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
        if name == "missing nondefault method" {
            assert!(report.contains("instance DescribeInt does not define method size"), "{report}");
            let line = source.lines().position(|line| line.contains("implicit instance DescribeInt")).unwrap() + 1;
            assert!(report.contains(&format!("bootstrap.check:{line}:")), "instance refusal lost its actual source declaration: {report}");
        }
        if name == "undeclared default" {
            assert!(report.contains("`thrice` is not a method of Describe"), "{report}");
        }
        let text = common::read_output(&dir, "class-default-interfaces.jsonl");
        if wanted == 0 {
            let interfaces: Vec<_> = text.lines().map(|line| Iface::from_json(line).expect("independent public interface reader")).collect();
            cinch::interface::verify_chain(&interfaces).expect("source dependency hashes refer to the emitted owner");
            assert!(interfaces.iter().all(|i| i.exports.values.iter().all(|v| !v.name.contains("#class-default:"))), "a default acquired a source-visible name");
            if !matches!(name, "term and type names stay separate in inherited annotations" | "nullary default field" | "class parameter annotation in inherited default" | "method local parameter annotation in inherited default") {
                let defining = interfaces.iter().find(|i| i.module == "Defaults").unwrap();
                let describe = defining.exports.signatures.iter().find(|s| s.identity == "Defaults.Describe").unwrap();
                assert_eq!(describe.methods[0].name, "size");
                assert_eq!(describe.methods[0].default, None);
                assert_eq!(describe.methods[1].name, "twice");
                let identity = describe.methods[1].default.clone().expect("checked default body identity");
                if name == "inherited default" { default_id = Some(identity); }
                else if name == "changed default" { assert_ne!(Some(identity), default_id); }
                else { assert_eq!(Some(identity), default_id, "{name}"); }
            }
        } else { assert!(text.is_empty(), "failed input retained stale interface output"); }
        println!("source class default case passed: {name}");
    }

    let producer = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_16");
    let consumer = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_17");
    let run = |source: &str| {
        std::fs::write(dir.join("source.cinch"), source).unwrap();
        std::process::Command::new(&exe).current_dir(&dir).output().unwrap()
    };
    let result = run(producer);
    assert_eq!(result.status.code(), Some(0), "produce separate class default: {}", common::read_output(&dir, "class-default-report.txt"));
    let interfaces = common::read_output(&dir, "class-default-interfaces.jsonl");
    let mut restore = interfaces.lines().map(|line| Iface::from_json(line).unwrap())
        .find(|iface| iface.module == "Restore").unwrap();
    let method = &restore.exports.signatures[0].methods[1];
    assert_eq!(method.name, "restored");
    assert!(method.default.is_some(), "the producer must carry the actual clauses");
    let interface = dir.join("Restore.cinchif");
    let write_manifest = |interfaces: &[&Iface]| {
        let mut rows = Vec::new();
        for iface in interfaces {
            let path = dir.join(format!("{}.cinchif", iface.module));
            std::fs::write(&path, iface.to_json()).unwrap();
            rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
        }
        rows.sort();
        std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    };
    write_manifest(&[&restore]);
    assert_eq!(run(consumer).status.code(), Some(0), "inherit from the interface alone: {}", common::read_output(&dir, "class-default-report.txt"));

    let native_source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_18"), &[("_n_producer", &(producer).to_string())]);
    let native = cinch::driver::check_sources_ifaces(&native_source, "native-default-owner.cinch").unwrap().1;
    cinch::interface::verify_chain(&native).expect("Native owner and prelude dependency chain");
    let native_restore = native.iter().find(|iface| iface.module == "Restore").unwrap();
    assert!(native_restore.exports.signatures[0].methods[1].default.is_some());
    let native_inputs: Vec<_> = native.iter().filter(|iface| iface.module != "Main").collect();
    write_manifest(&native_inputs);
    assert_eq!(run(consumer).status.code(), Some(0), "inherit Native owner clauses in Cinch: {}", common::read_output(&dir, "class-default-report.txt"));

    let body = restore.exports.signatures[0].methods[1].default.take().unwrap();
    write_manifest(&[&restore]);
    assert_eq!(run(consumer).status.code(), Some(4), "the class no longer provides a default");
    assert!(common::read_output(&dir, "class-default-report.txt").contains("does not define method restored"));

    let clauses = body.to_json();
    restore.exports.signatures[0].methods[1].default = Some(body);
    write_manifest(&[&restore]);
    let document = restore.to_json();
    let altered_clauses = clauses.replace("\"x\"", "\"different\"");
    assert_ne!(clauses, altered_clauses);
    let tampered = document.replace(&clauses, &altered_clauses);
    let altered = Iface::from_json(&tampered).expect("the altered clauses still have the canonical shape");
    assert_ne!(restore.iface_hash(), altered.iface_hash());
    std::fs::write(&interface, tampered).unwrap();
    assert_eq!(run(consumer).status.code(), Some(90), "the manifest must authenticate the original default clauses");

    let fingerprint_only = document.replace(&clauses, "\"12345\"");
    assert!(Iface::from_json(&fingerprint_only).is_err(), "a digest is not a default clause array");
    std::fs::write(&interface, fingerprint_only).unwrap();
    assert_eq!(run(consumer).status.code(), Some(90), "the Cinch loader must reject the same malformed contract");

    let packet_owner = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_19");
    write_manifest(&[]);
    assert_eq!(run(packet_owner).status.code(), Some(0), "produce the default and nominal contracts: {}", common::read_output(&dir, "class-default-report.txt"));
    let dependencies: Vec<_> = common::read_output(&dir, "class-default-interfaces.jsonl")
        .lines().map(|line| Iface::from_json(line).unwrap()).collect();
    cinch::interface::verify_chain(&dependencies).expect("checked owner and nominal dependency");
    write_manifest(&dependencies.iter().collect::<Vec<_>>());
    let packet_consumer = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_20");
    assert_eq!(run(packet_consumer).status.code(), Some(0), "retain the inherited nominal contract: {}", common::read_output(&dir, "class-default-report.txt"));
    let generated = common::read_output(&dir, "class-default-interfaces.jsonl");
    let main = generated.lines().map(|line| Iface::from_json(line).unwrap())
        .find(|iface| iface.module == "Main").unwrap();
    let packets = dependencies.iter().find(|iface| iface.module == "Packets").unwrap();
    assert!(main.imports.iter().any(|reference| reference.module == "Packets" && reference.iface_hash == packets.iface_hash()),
        "the retained default's method mentions a nominal owned by the transitive module");
    let mut chain = dependencies;
    chain.push(main);
    cinch::interface::verify_chain(&chain).expect("direct checked dependency identities");

    let law_owner = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts");
    let law_client = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_2");
    write_manifest(&[]);
    assert_eq!(run(law_owner).status.code(), Some(0), "{}", common::read_output(&dir, "class-default-report.txt"));
    let cinch_owner = common::read_output(&dir, "class-default-interfaces.jsonl").lines()
        .map(|line| Iface::from_json(line).unwrap()).find(|iface| iface.module == "LawOwner").unwrap();
    let law_source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_21"), &[("_n_law_owner", &(law_owner).to_string())]);
    let rust_interfaces = cinch::driver::check_sources_ifaces(&law_source, "law-owner.cinch").unwrap().1;
    cinch::interface::verify_chain(&rust_interfaces).unwrap();
    let rust_owner = rust_interfaces.iter().find(|iface| iface.module == "LawOwner").unwrap();
    assert_eq!(cinch_owner.exports.signatures[0].laws, rust_owner.exports.signatures[0].laws);
    assert!(cinch_owner.exports.signatures[0].laws.iter().all(|law| law.syntax_json().is_some()));
    assert!(cinch_owner.exports.signatures[0].methods.iter().find(|method| method.name == "private-reverse").unwrap().exports.is_empty());
    let rust_manifest: Vec<_> = rust_interfaces.iter().filter(|iface| iface.module != "Main").collect();
    for interfaces in [vec![&cinch_owner], rust_manifest] {
        write_manifest(&interfaces);
        assert_eq!(run(law_client).status.code(), Some(0), "{}", common::read_output(&dir, "class-default-report.txt"));
        let checked = common::read_output(&dir, "class-default-interfaces.jsonl").lines()
            .map(|line| Iface::from_json(line).unwrap()).find(|iface| iface.module == "Main").unwrap();
        assert_eq!(checked.laws.len(), 2);
        for (method, law) in [("reverse-value", "involution"), ("private-reverse", "private-involution")] {
            let fact = checked.laws.iter().find(|fact| fact.law == law).unwrap();
            assert_eq!(fact.instance, "Main.ReverseBool");
            assert_eq!(fact.status, "checked (2 samples)");
            let invalid = law_client.replace(&format!("{method} x = if x then False else True"), &format!("{method} x = False"));
            assert_eq!(run(&invalid).status.code(), Some(4));
            let refused = common::read_output(&dir, "class-default-report.txt");
            assert!(refused.contains(&format!("instance `ReverseBool` breaks class law `Reverse.{law}` on a Boolean sample")), "{refused}");
            assert!(common::read_output(&dir, "class-default-interfaces.jsonl").is_empty());
        }
        let leaked = law_client.replace("main = 0", "main = if private-reverse True then 0 else 1");
        assert_eq!(run(&leaked).status.code(), Some(4));
        assert!(common::read_output(&dir, "class-default-report.txt").contains("name is not in scope: private-reverse"));
    }

    write_manifest(&[]);
    let finite_fields = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_3");
    let report = || common::read_output(&dir, "class-default-report.txt");
    assert_eq!(run(finite_fields).status.code(), Some(0), "{}", report());
    let checked = common::read_output(&dir, "class-default-interfaces.jsonl").lines()
        .map(|line| Iface::from_json(line).unwrap()).find(|iface| iface.module == "FiniteFields").unwrap();
    for (law, samples) in [("assoc", 8), ("left-unit", 2), ("left-choice", 4)] {
        let observation = checked.laws.iter().find(|fact| fact.law == law).unwrap();
        assert_eq!(observation.status, format!("checked ({samples} samples)"));
    }
    for (original, changed, law, dictionary) in [
        ("empty-value = Ticket 0", "empty-value = Ticket 1", "Empty.left-unit", "EmptyTicket"),
        ("prefer x y = x", "prefer x y = y", "Prefer.left-choice", "PreferBox"),
    ] {
        assert_eq!(run(&finite_fields.replace(original, changed)).status.code(), Some(4), "{}", report());
        assert!(report().contains(&format!("instance `{dictionary}` breaks class law `FiniteFields.{law}` on a finite constructor sample")), "{}", report());
        assert!(common::read_output(&dir, "class-default-interfaces.jsonl").is_empty());
    }

    let unsampled = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_4");
    assert_eq!(run(unsampled).status.code(), Some(0), "{}", report());
    let checked = common::read_output(&dir, "class-default-interfaces.jsonl").lines()
        .map(|line| Iface::from_json(line).unwrap()).find(|iface| iface.module == "Unsampled").unwrap();
    let native = cinch::driver::check_sources_ifaces(unsampled, "unsampled-laws.cinch").unwrap().1;
    let expected = native.iter().find(|iface| iface.module == "Unsampled").unwrap();
    let expected = Iface::from_json(&expected.to_json()).unwrap();
    assert_eq!(checked.laws.len(), 3);
    assert_eq!(checked.laws, expected.laws);
    assert!(checked.laws.iter().all(|row| row.class == "Unsampled.Keep"));
    assert!(checked.laws.iter().any(|row| row.status == "not checked (the instance's dictionaries do not resolve)"));
    assert!(checked.laws.iter().any(|row| row.status == "not checked (no samples for the law binder `x :: Unsampled.Endo a`)"));

    let recursive_law = common::cinch_corpus::source("bootstrap_source_instances", "source_class_defaults_are_checked_at_the_owner_and_inherited_with_closed_contracts_5");
    assert_eq!(run(recursive_law).status.code(), Some(0), "{}", report());
    let checked = common::read_output(&dir, "class-default-interfaces.jsonl").lines()
        .map(|line| Iface::from_json(line).unwrap()).find(|iface| iface.module == "RecursiveLaw").unwrap();
    assert_eq!(checked.laws[0].status, "not checked (the checked finite equation exhausted the sample work budget)");

    common::cleanup(&dir);
}
