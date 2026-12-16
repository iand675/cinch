//! Conditional implementations retain callable proof contracts, never a general dictionary.
mod common;
use common::source_frontend::{check_source_interfaces, check_sources};
use cinch::interface::Iface;

#[test]
fn checked_conditional_declarations_follow_actual_dictionary_slots() {
    let interfaces = check_source_interfaces(common::cinch_corpus::source("interface_conditional_methods", "checked_conditional_declarations_follow_actual_dictionary_slots"), "conditional-declarations.cinch").unwrap();
    let nat = interfaces.iter().find(|iface| iface.module == "data/nat").unwrap();
    let sub = nat.exports.instances.iter().find(|instance| instance.id == "data/nat.Sub_Nat").unwrap();
    assert!(sub.resolved.is_none(), "a conditional implementation must not become an unrestricted dictionary factory");
    assert_eq!(sub.method_contracts.len(), 1);
    let method = &sub.method_contracts[0];
    let checked = &method.checked;
    assert_eq!(sub.methods[method.slot as usize], checked.implementation);
    assert!(checked.head.scheme.contains("algebra/arithmetic.Sub Nat"), "{}", checked.head.scheme);
    use cinch::interface::GuardedNatExpr::{Argument, Subtract};
    let body = checked.body.as_ref().expect("conditional subtraction has a guarded body");
    assert_eq!(body.parameters, 2);
    assert_eq!(body.root, Subtract(Box::new(Argument(0)), Box::new(Argument(1))));
    assert!(checked.resolved.scheme.contains("y <= x"), "{}", checked.resolved.scheme);
    assert!(checked.resolved.scheme.contains("x: Nat") && checked.resolved.scheme.contains("y: Nat"), "{}", checked.resolved.scheme);
    assert_eq!(Iface::from_json(&nat.to_json()).unwrap().to_json(), nat.to_json());
    let mut changed = nat.clone();
    let contract = changed.exports.instances.iter_mut().find(|instance| instance.id == sub.id).unwrap();
    contract.method_contracts[0].checked.resolved.scheme.push(' ');
    assert_ne!(changed.iface_hash(), nat.iface_hash(), "checked implementation contracts enter dependency identity");
    let mut forged = nat.clone();
    let contract = forged.exports.instances.iter_mut().find(|instance| instance.id == sub.id).unwrap();
    contract.method_contracts[0].checked.implementation = "data/nat.Add_Nat.+".into();
    assert!(Iface::from_json(&forged.to_json()).is_err(), "actual slot association cannot be replaced by a same-carrier method");
    for (body, accepted) in [
        (common::cinch_corpus::source("interface_conditional_methods", "checked_conditional_declarations_follow_actual_dictionary_slots_2"), true),
        (common::cinch_corpus::source("interface_conditional_methods", "checked_conditional_declarations_follow_actual_dictionary_slots_3"), false),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("interface_conditional_methods", "checked_conditional_declarations_follow_actual_dictionary_slots_4"), &[("_n_body", &(body).to_string())]);
        let result = check_sources(&source, "conditional-precondition.cinch");
        assert_eq!(result.is_ok(), accepted, "{body}: {result:?}");
        if let Err(error) = result {
            assert!(error.contains("<="), "expected the subtraction guard: {error}");
        }
    }
}
