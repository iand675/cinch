//! Checked byte observations retain their input carrier, scope and primitive identity.
mod common;

fn fixture_sources(dir: &std::path::Path) -> std::collections::BTreeMap<std::ffi::OsString, Vec<u8>> {
    std::fs::read_dir(dir).unwrap().map(|item| item.unwrap().path())
        // source.cinch is runtime-fed input written after compiler creation.
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "cinch") && p.file_name().unwrap() != "source.cinch")
        .map(|p| (p.file_name().unwrap().to_owned(), std::fs::read(p).unwrap())).collect()
}
fn build_observer(dir: &std::path::Path, name: &str, cache_variable: &str) -> std::path::PathBuf {
    if let Some(path) = std::env::var_os(cache_variable) {
        assert!(common::external_frontend::configured().unwrap().is_none(), "a cached Native fixture cannot replace the selected Cinch frontend");
        let path = std::path::PathBuf::from(path).canonicalize().unwrap();
        assert_eq!(fixture_sources(dir), fixture_sources(path.parent().unwrap()), "cached observer compiler inputs changed");
        path
    } else { common::build(dir, "Main.cinch", name).expect("build actual Cinch observation checker") }
}
#[test]
fn byte_observations_recheck_typed_input_scope_and_runtime_identity() {
    let dir=common::project("byte_observations", &[
        ("cinch/type.cinch",include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch",include_str!("../../compiler/cinch/core.cinch")),
        ("Main.cinch",include_str!("../../compiler/programs/Run.ByteObservations.cinch")),
    ]);
    let exe=common::build(&dir,"Main.cinch","byte-observations").expect("build byte observation checker");
    for size in [0,1,17,129,4096] {
        std::fs::write(dir.join("nonce.txt"),vec![b'x';size]).unwrap();
        let result=std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(result.status.code(),Some(0),"observation check {size}; project {}\n{}",dir.display(),String::from_utf8_lossy(&result.stderr));
    }
    common::cleanup(&dir);
}

#[test]
fn source_observations_use_declared_primitive_identity_and_actual_buffer() {
    let dir=common::project("source_byte_observations", &[
        ("cinch/check.cinch",include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch",include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch",include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch",include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch",include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch",include_str!("../../compiler/programs/Run.SourceRefinements.cinch")),
    ]);
    let exe=build_observer(&dir,"source-observations","CINCH_TEST_BYTE_SOURCE_EMITTER");
    let cases=[
        ("byte read Int-promoted range alias",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer"),0),
        ("byte read rejects stronger bounds",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_2"),4),
        ("failed refinement keeps primary obligation",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_3"),4),
        ("forall observation carrier",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_4"),4),
        ("local function observation carrier",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_5"),4),
        ("typed polymorphic byte helper",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_6"),0),
        ("nested pure identity helpers",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_7"),0),
        ("ordinary byte helper has no identity authority",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_8"),4),
        ("wrong typed identity helper",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_9"),4),
        ("checked total buffer selection",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_32"),0),
        ("buffer selection cannot exchange arguments",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_33"),4),
        ("effectful buffer selection has no observation authority",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_10"),4),
        ("checked nested constructor projection",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_11"),0),
        ("projection facts retain the input value",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_12"),4),
        ("projection facts retain the selected field",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_13"),4),
        ("partial constructor projection has no observation authority",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_14"),4),
        ("nonnegative observation",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_15"),0),
        ("machine-sized observation",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_16"),0),
        ("refined buffer introduction","keep: (extent b > 0) => (b: Bytes) -> { out: Bytes | extent out > 0 }\n  keep b = b",0),
        ("named buffer refinement",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_17"),0),
        ("wrong buffer refinement","bad: (extent b > 0) => (b: Bytes) -> (c: Bytes) -> { out: Bytes | extent out > 0 }\n  bad b c = c",4),
        ("actual result identity",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_18"),0),
        ("using actual buffer","keep: (n < extent b) => (b: Bytes) -> (n: Nat) -> { out: Nat | out < extent b }\n  keep b n = n",0),
        ("primitive branch fact",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_19"),0),
        ("once-bound observation",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_20"),0),
        ("arithmetic observation",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_21"),0),
        ("different buffer cannot borrow fact","bad: (extent b > 0) => (b: Bytes) -> (c: Bytes) -> { out: Nat | out > 0 }\n  bad b c = extent c",4),
        // This original input returns one: its zero-returning helper makes
        // the false result branch unreachable. Actual checked body reduction
        // can prove that now. Keep it, and make name authority's negative
        // case claim an observation the ordinary function cannot establish.
        ("ordinary certified body proves branch unreachable",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_22"),0),
        ("ordinary name cannot lend fact",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_23"),4),
        ("ordinary certified body keeps its own result",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_24"),0),
        ("wrong source index operand",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_25"),4),
        ("ordinary certified observation type call",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_26"),0),
        ("ordinary observation type call cannot claim another result",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_27"),4),
        ("recursive observation type call stays opaque",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_28"),4),
        ("missing bound buffer",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_34"),4),
        ("observation cannot strengthen",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_29"),4),
        ("observation scope cannot escape",common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_30"),4),
    ];
    for (name,body,status) in cases {
        let source=common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_byte_observations", "source_observations_use_declared_primitive_identity_and_actual_buffer_31"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"),&source).unwrap();
        let result=std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report=common::read_output(&dir,"refinement-report.txt");
        assert_eq!(result.status.code(),Some(status),"{name}; project {}\n{source}\n{report}\n{}",dir.display(),String::from_utf8_lossy(&result.stderr));
        if name == "failed refinement keeps primary obligation" {
            assert!(report.contains("refinement predicate is not established") && report.contains("obligation"), "{name}: {report}");
            assert!(!report.contains("non-exhaustive") && report.lines().count() == 1, "later valid bodies must not add recovery diagnostics: {report}");
        }
        if name == "ordinary byte helper has no identity authority" { assert!(report.contains("byte observation input needs checked pure total reification"), "{name}: {report}"); }
        if name == "wrong typed identity helper" { assert!(report.contains("Bytes"), "{name}: {report}"); }
        if name == "buffer selection cannot exchange arguments" { assert!(report.contains("refinement predicate is not established"), "{name}: {report}"); }
        if name == "effectful buffer selection has no observation authority" { assert!(report.contains("byte observation input needs checked pure total reification"), "{name}: {report}"); }
        if name == "projection facts retain the input value" || name == "projection facts retain the selected field" {
            assert!(report.contains("refinement predicate is not established"), "{name}: {report}");
        }
        if name == "partial constructor projection has no observation authority" {
            assert!(report.contains("byte observation input needs checked pure total reification"), "{name}: {report}");
        }
        if name == "forall observation carrier" || name == "local function observation carrier" { assert!(report.contains("Bytes"), "{name}: {report}"); }
    }
    common::cleanup(&dir);
}


#[test]
fn imported_observation_identity_survives_a_renamed_facade() {
    use cinch::interface::Iface;
    fn quote(s:&str)->String {
        let mut out=String::from("\"");
        for c in s.chars(){match c{'"'=>out.push_str("\\\""),'\\'=>out.push_str("\\\\"),c if c<='\u{1f}'=>out.push_str(&format!("\\u{:04x}",c as u32)),c=>out.push(c)}}
        out.push('"');out
    }
    let producer=common::project("byte_observation_producer",&[
        ("A.cinch",common::cinch_corpus::source("bootstrap_byte_observations", "quote")),
        ("Facade.cinch",common::cinch_corpus::source("bootstrap_byte_observations", "quote_2")),
        ("Main.cinch",common::cinch_corpus::source("bootstrap_byte_observations", "quote_3")),
    ]);
    common::check_library_fixture_native(&producer,"Main.cinch").expect("emit real primitive/facade interfaces");
    let bytes = Iface::from_json(&std::fs::read_to_string(producer.join("build/Data.Bytes.cinchif")).unwrap()).unwrap();
    let value = bytes.exports.values.iter().find(|value| value.symbol == "Data.Bytes.bytes-len").unwrap();
    let foreign = bytes.exports.foreign.iter().find(|foreign| foreign.external == "cinch.runtime.bytesLen").unwrap();
    assert_eq!(foreign.ty, value.scheme, "the intrinsic and exported value use the same defining type spelling");
    let dir=common::project("imported_byte_observations",&[
        ("cinch/check.cinch",include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch",include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch",include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch",include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch",include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch",include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch",include_str!("../../compiler/programs/Run.ImportedPreconditions.cinch")),
    ]);
    let mut rows=Vec::new();
    for entry in std::fs::read_dir(producer.join("build")).unwrap(){
        let path=entry.unwrap().path();
        if path.extension().is_some_and(|s|s=="cinchif"){
            let iface=Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if iface.module!="Main"{rows.push(format!("[{},{},{}]",quote(&iface.module),quote(&iface.iface_hash()),quote(&path.display().to_string())));}
        }
    }
    rows.sort();std::fs::write(dir.join("interfaces.json"),format!("{{\"schema\":1,\"interfaces\":[{}]}}",rows.join(","))).unwrap();
    let exe=build_observer(&dir,"imported-byte-observations","CINCH_TEST_BYTE_IMPORT_EMITTER");
    for (name,body,status) in [
        ("checked base refinement result",common::cinch_corpus::source("bootstrap_byte_observations", "quote_4"),0),
        ("checked base refinement branch",common::cinch_corpus::source("bootstrap_byte_observations", "quote_5"),0),
        ("once-bound checked base result",common::cinch_corpus::source("bootstrap_byte_observations", "quote_6"),0),
        ("renamed primitive result",common::cinch_corpus::source("bootstrap_byte_observations", "quote_7"),0),
        ("renamed primitive branch",common::cinch_corpus::source("bootstrap_byte_observations", "quote_8"),0),
        ("defining using identity","keep: (n < measure b) => (b: Bytes) -> (n: Nat) -> { out: Nat | out < measure b }\n  keep b n = n",0),
        ("different buffer","bad: (measure b > 0) => (b: Bytes) -> (c: Bytes) -> { out: Nat | out > 0 }\n  bad b c = measure c",4),
        ("local shadow uses its own certified body",common::cinch_corpus::source("bootstrap_byte_observations", "quote_9"),0),
        ("local shadow cannot claim another result",common::cinch_corpus::source("bootstrap_byte_observations", "quote_10"),4),
        ("local shadow cannot borrow the primitive observation",common::cinch_corpus::source("bootstrap_byte_observations", "quote_11"),4),
    ]{
        let source=common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_byte_observations", "quote_12"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"),&source).unwrap();
        let result=std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report=common::read_output(&dir,"imported-report.txt");
        assert_eq!(result.status.code(),Some(status),"{name}; project {}\n{source}\n{report}\n{}",dir.display(),String::from_utf8_lossy(&result.stderr));
    }
    let a_path=producer.join("build/A.cinchif");
    let original=Iface::from_json(&std::fs::read_to_string(&a_path).unwrap()).unwrap();
    for (label,mutated_field,expected_message) in [
        ("carrier declaration disagreement","type","foreign/value schemes disagree"),
        ("wrong intrinsic ABI","abi","ABI contract"),
    ] {
        let mut changed=original.clone();
        let contract=changed.exports.foreign.iter_mut().find(|x|x.external=="cinch.runtime.bytesLen").unwrap();
        if mutated_field=="type" { contract.ty="(Nat -> Nat)".into(); } else { contract.abi="imaginary".into(); }
        std::fs::write(&a_path,changed.to_json()).unwrap();
        let mut input_rows=Vec::new();
        for entry in std::fs::read_dir(producer.join("build")).unwrap(){
            let path=entry.unwrap().path();
            if path.extension().is_some_and(|s|s=="cinchif"){
                let iface=Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
                if iface.module!="Main" && iface.module!="Facade" {input_rows.push(format!("[{},{},{}]",quote(&iface.module),quote(&iface.iface_hash()),quote(&path.display().to_string())));}
            }
        }
        input_rows.sort();std::fs::write(dir.join("interfaces.json"),format!("{{\"schema\":1,\"interfaces\":[{}]}}",input_rows.join(","))).unwrap();
        std::fs::write(dir.join("source.cinch"),common::cinch_corpus::source("bootstrap_byte_observations", "quote_13")).unwrap();
        let result=std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report=common::read_output(&dir,"imported-report.txt");
        assert_eq!(result.status.code(),Some(4),"{label}: {report}");
        assert!(report.contains(expected_message),"{label}: {report}");
    }
    // A shape-correct body certificate must still agree with the actual
    // intrinsic: a constant-zero Bytes -> Nat graph cannot describe bytesLen.
    let mut changed = original.clone();
    changed.exports.values.iter_mut().find(|v| v.name == "extent").unwrap().total_body = Some(cinch::total::CheckedGraph::check(vec![cinch::total::Definition {
        identity: "A.extent".into(), parameters: vec![cinch::total::Sort::Bytes], result: cinch::total::Sort::Nat,
        body: cinch::total::Expr::Number { sort: cinch::total::Sort::Nat, decimal: "0".into() },
    }]).unwrap());
    std::fs::write(&a_path, changed.to_json()).unwrap();
    let mut input_rows = Vec::new();
    for entry in std::fs::read_dir(producer.join("build")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|s| s == "cinchif") {
            let iface = Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if iface.module != "Main" && iface.module != "Facade" { input_rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string()))); }
        }
    }
    input_rows.sort(); std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", input_rows.join(","))).unwrap();
    let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "imported-report.txt");
    assert_eq!(result.status.code(), Some(4), "contradictory primitive body: {report}");
    assert!(report.contains("observation body disagrees with its primitive"), "{report}");
    common::cleanup(&producer);common::cleanup(&dir);
}
