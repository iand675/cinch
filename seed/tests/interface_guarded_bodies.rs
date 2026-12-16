//! Guarded body transport follows checked code, not a method spelling.
mod common;

use common::source_frontend::{check_source_interfaces, check_sources, run_source};
use cinch::interface::{GuardedNatExpr, Iface};

fn provider(body: &str) -> Iface {
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("interface_guarded_bodies", "provider"), &[("_n_body", &(body).to_string())]);
    check_source_interfaces(&source, "guarded-body-provider.cinch").unwrap().into_iter().find(|iface| iface.module == "A").unwrap()
}
#[test]
fn guarded_bodies_retain_actual_code_and_formal_scope() {
    let interfaces = check_source_interfaces(common::cinch_corpus::source("interface_guarded_bodies", "guarded_bodies_retain_actual_code_and_formal_scope"), "guarded-base.cinch").unwrap();
    let nat = interfaces.iter().find(|iface| iface.module == "Data.Nat").unwrap();
    let method = &nat.exports.instances.iter().find(|instance| instance.id == "Data.Nat.Sub_Nat").unwrap().method_contracts[0];
    let body = method.checked.body.as_ref().expect("actual Nat subtraction body");
    assert_eq!(body.parameters, 2);
    assert_eq!(body.root, GuardedNatExpr::Subtract(Box::new(GuardedNatExpr::Argument(0)), Box::new(GuardedNatExpr::Argument(1))));
    let original = provider("nat-sub x y");
    let changed = provider("x");
    let contract = |iface: &Iface| iface.exports.instances.iter().find(|instance| instance.id == "A.Operation_Nat").unwrap().method_contracts[0].checked.clone();
    let first = contract(&original); let second = contract(&changed);
    assert_eq!(first.implementation, second.implementation);
    assert_eq!(first.resolved, second.resolved);
    assert_eq!(first.body.as_ref().unwrap().root,
        GuardedNatExpr::Subtract(Box::new(GuardedNatExpr::Argument(0)), Box::new(GuardedNatExpr::Argument(1))));
    assert_ne!(first.body, second.body, "same class/slot/scheme cannot supply a body equation");
    assert_eq!(second.body.unwrap().root, GuardedNatExpr::Argument(0));
    assert_ne!(original.iface_hash(), changed.iface_hash(), "actual guarded body changes invalidate dependent interfaces");
    assert_eq!(Iface::from_json(&original.to_json()).unwrap().to_json(), original.to_json());
    let mut forged = original.clone();
    forged.exports.instances.iter_mut().find(|instance| instance.id == "A.Operation_Nat").unwrap().method_contracts[0].checked.body.as_mut().unwrap().root = GuardedNatExpr::Argument(2);
    assert!(Iface::from_json(&forged.to_json()).is_err(), "a body cannot read outside its actual formal scope");
    let mut too_deep = original.clone();
    let root = &mut too_deep.exports.instances.iter_mut().find(|instance| instance.id == "A.Operation_Nat").unwrap().method_contracts[0].checked.body.as_mut().unwrap().root;
    for _ in 0..65 { *root = GuardedNatExpr::Subtract(Box::new(GuardedNatExpr::Argument(0)), Box::new(root.clone())); }
    assert!(Iface::from_json(&too_deep.to_json()).is_err(), "body transport has the same bounded depth as its checked producer");
}

#[test]
fn source_conditional_methods_require_evidence_at_each_call() {
    let declarations = common::cinch_corpus::source("interface_guarded_bodies", "source_conditional_methods_require_evidence_at_each_call");
    let good = common::cinch_corpus::fill(&common::cinch_corpus::source("interface_guarded_bodies", "source_conditional_methods_require_evidence_at_each_call_2"), &[("_n_declarations", &(declarations).to_string())]);
    assert_eq!(run_source(&good).expect("call under the branch fact"), 0);
    let missing = common::cinch_corpus::fill(&common::cinch_corpus::source("interface_guarded_bodies", "source_conditional_methods_require_evidence_at_each_call_3"), &[("_n_declarations", &(declarations).to_string())]);
    assert!(check_sources(&missing, "unguarded-call.cinch").is_err());
    let generic = common::cinch_corpus::fill(&common::cinch_corpus::source("interface_guarded_bodies", "source_conditional_methods_require_evidence_at_each_call_4"), &[("_n_declarations", &(declarations).to_string())]);
    assert!(check_sources(&generic, "unguarded-dictionary.cinch").is_err());
}
