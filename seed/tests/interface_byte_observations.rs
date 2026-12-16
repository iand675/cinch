//! The real Native producer closes primitive observations across private aliases.
mod common;
use cinch::interface::Iface;
fn quote(text:&str)->String {
    let mut out=String::from("\"");
    for c in text.chars(){match c{'"'=>out.push_str("\\\""),'\\'=>out.push_str("\\\\"),c if c<='\u{1f}'=>out.push_str(&format!("\\u{:04x}",c as u32)),c=>out.push(c)}}
    out.push('"');out
}
#[test]
fn private_observations_close_over_the_kernel_and_actual_buffer_identity() {
    let source=common::project("observation_contract_producer",&[
        ("A.cinch",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity")),
        ("Facade.cinch",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_10")),
        ("Main.cinch",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_2")),
    ]);
    common::check_library_fixture_native(&source,"Main.cinch").expect("check and emit real observation contracts");
    let a=Iface::from_json(&std::fs::read_to_string(source.join("build/A.cinchif" )).unwrap()).unwrap();
    for name in ["take-at","copy-size","make-positive","read-positive"] {
        let export=a.exports.values.iter().find(|v|v.name==name).unwrap();
        assert!(export.resolved.is_some(),"{name}: {export:?}");
    }
    assert!(a.exports.values.iter().find(|v|v.name=="copy-size").unwrap().resolved.as_ref().unwrap().scheme.contains("b.bytesLen"));
    assert!(a.exports.values.iter().find(|v|v.name=="make-positive").unwrap().resolved.as_ref().unwrap().nominals.iter().any(|n|n.identity=="A.PositiveBytes" && n.refinement.as_ref().is_some_and(|r|r.predicate.contains("b.bytesLen"))));
    let ordinary=a.exports.values.iter().find(|v|v.name=="not-portable").unwrap().resolved.as_ref().expect("ordinary checked measure retains its own defining body");
    assert!(ordinary.scheme.contains("A.bytes-len") && !ordinary.scheme.contains("b.bytesLen"), "{}", ordinary.scheme);
    assert_eq!(ordinary.measures.len(),1);
    let measure=&ordinary.measures[0];
    assert_eq!(measure.identity,"A.bytes-len");
    assert_eq!(measure.resolved.scheme,"(Nat -> Nat)");
    assert!(a.exports.values.iter().all(|v|v.name!="bytes-len"),"private measure body does not grant a source name");
    assert_eq!(measure.total_body.get("A.bytes-len").unwrap().body,cinch::total::Expr::Local(0));
    let dir=common::project("observation_contract_consumer",&[
        ("cinch/check.cinch",include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch",include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch",include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch",include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch",include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch",include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch",include_str!("../../compiler/programs/Run.ImportedPreconditions.cinch")),
    ]);
    let mut rows=Vec::new();
    for entry in std::fs::read_dir(source.join("build")).unwrap(){
        let path=entry.unwrap().path();
        if path.extension().is_some_and(|e|e=="cinchif"){
            let iface=Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if iface.module!="Main" {rows.push(format!("[{},{},{}]",quote(&iface.module),quote(&iface.iface_hash()),quote(&path.display().to_string())));}
        }
    }
    rows.sort();std::fs::write(dir.join("interfaces.json"),format!("{{\"schema\":1,\"interfaces\":[{}]}}",rows.join(","))).unwrap();
    let exe=common::build(&dir,"Main.cinch","observation-contracts").expect("build real imported observation contract checker");
    for (name,body,status) in [
        ("checked result closes private primitive",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_11"),0),
        ("wrong buffer cannot borrow size",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_12"),4),
        ("unchecked bound cannot discharge condition",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_3"),4),
        ("private buffer refinement survives facade",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_4"),0),
        ("private refinement requires its proof",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_5"),4),
        ("private primitive remains hidden",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_6"),4),
        ("private type remains hidden",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_7"),4),
        ("wire operation is not source binding",common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_8"),4),
    ]{
        let input=common::cinch_corpus::fill(&common::cinch_corpus::source("interface_byte_observations", "private_observations_close_over_the_kernel_and_actual_buffer_identity_9"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"),&input).unwrap();
        let result=std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report=common::read_output(&dir,"imported-report.txt");
        assert_eq!(result.status.code(),Some(status),"{name}; project {}\n{input}\n{report}\n{}",dir.display(),String::from_utf8_lossy(&result.stderr));
    }
    common::cleanup(&source);common::cleanup(&dir);
}
