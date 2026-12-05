//! Generated ISA probes are admitted by their canonical grammar and word ABI,
//! never by broadly trusting the reserved compiler namespace.
use std::{fs, path::Path};
use cinch_bootstrap::{bootstrap_objects::admitted_interface_identities, json::{self, Json}};

fn package() -> Json {
    json::obj([("modules", Json::Array(vec![json::obj([("name", Json::Str("Data.Core".into()))])]))])
}
fn metadata(target: &str, symbol: &str) -> Json {
    json::obj([
        ("target", Json::Str(target.into())),
        ("interfaces", Json::Array(vec![json::obj([
            ("module", Json::Str("Data.Core".into())),
            ("iface_hash", Json::Str("checked".into())),
            ("interface", json::obj([("module", Json::Str("Data.Core".into()))])),
        ])])),
        ("units", Json::Array(vec![json::obj([
            ("symbol", Json::Str(symbol.into())),
            ("closure_entry", Json::Str(format!("{symbol}.object-closure"))),
            ("arity", Json::Int(1)),
            ("params", Json::Array(vec![Json::Str("R".into())])),
            ("result", Json::Str("R".into())),
        ])])),
    ])
}
fn unit(metadata: &mut Json) -> &mut std::collections::BTreeMap<String,Json> {
    metadata.as_object_mut().unwrap().get_mut("units").unwrap().as_array_mut().unwrap()[0].as_object_mut().unwrap()
}
#[test]
fn accepts_actual_emitted_arm_probes_and_canonical_x86_masks() {
    for (target, suffixes) in [
        ("aarch64-apple-darwin", vec!["1", "80", "200", "10000", "20000", "7fffffffffff"]),
        ("aarch64-unknown-linux-gnu", vec!["1", "80", "40000", "7fffffffffff"]),
        ("x86_64-unknown-linux-gnu", vec!["1", "100", "400000", "ffffffffffff"]),
    ] {
        for suffix in suffixes {
            let document=metadata(target,&format!("__cinch.cpu_has_isa_{suffix}"));
            assert!(admitted_interface_identities(&document,&package()).is_ok(), "{target} {suffix}");
        }
    }
}
#[test]
fn rejects_noncanonical_unknown_cross_arch_and_reserved_names() {
    for symbol in [
        "__cinch.cpu_has_isa_", "__cinch.cpu_has_isa_0", "__cinch.cpu_has_isa_01",
        "__cinch.cpu_has_isa_A", "__cinch.cpu_has_isa_0x1", "__cinch.cpu_has_isa_-1",
        "__cinch.cpu_has_isa_800000000000", "__cinch.cpu_has_isa_fffffffffffffffff",
        "__cinch.cpu_has_isa_1.extra", "__cinch.cpu_has_isa_1$mv_base", "__cinch.other",
        "Cinch.Target.cpu_has_isa_1",
    ] {
        assert!(admitted_interface_identities(&metadata("aarch64-apple-darwin",symbol),&package()).is_err(), "{symbol}");
    }
    assert!(admitted_interface_identities(&metadata("wasm32-unknown-unknown","__cinch.cpu_has_isa_1"),&package()).is_err());
    assert!(admitted_interface_identities(&metadata("x86_64-unknown-linux-gnu","__cinch.cpu_has_isa_1000000000000"),&package()).is_err());
}
#[test]
fn requires_exact_emitted_word_abi_and_closure_identity() {
    for (key,value) in [
        ("arity", Json::Int(0)), ("arity", Json::Int(2)),
        ("params", Json::Array(vec![Json::Str("O".into())])),
        ("params", Json::Array(vec![])), ("result", Json::Str("O".into())),
        ("closure_entry", Json::Str("Cinch.Core.hidden.object-closure".into())),
    ] {
        let mut document=metadata("aarch64-apple-darwin","__cinch.cpu_has_isa_1");
        unit(&mut document).insert(key.into(),value);
        assert!(admitted_interface_identities(&document,&package()).is_err(), "{key}");
    }
}
#[test]
fn package_cannot_claim_the_reserved_generated_namespace() {
    for name in ["__cinch", "__cinch.Nested"] {
        let mut package=package();
        package.as_object_mut().unwrap().get_mut("modules").unwrap().as_array_mut().unwrap()
            .push(json::obj([("name",Json::Str(name.into()))]));
        assert!(admitted_interface_identities(&metadata("aarch64-apple-darwin","__cinch.cpu_has_isa_1"),&package).is_err());
    }
}
#[test]
fn admission_masks_track_the_canonical_compiler_isa_registry() {
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let source=fs::read_to_string(root.join("seed/src/isa.rs")).unwrap();
    let mut masks=[0u64;2];
    for line in source.lines().filter_map(|line|line.strip_prefix("pub const ISA_")) {
        let (name,definition)=line.split_once(':').unwrap();
        let (_,bit)=definition.split_once("1 << ").unwrap();
        let shift:u32=bit.trim().trim_end_matches(';').parse().unwrap();
        masks[usize::from(!name.starts_with("ARM_"))] |= 1u64 << shift;
    }
    assert_eq!(masks,[0x7fff_ffff_ffff,0xffff_ffff_ffff],"new ISA capabilities need an explicit admission-policy update");
}
