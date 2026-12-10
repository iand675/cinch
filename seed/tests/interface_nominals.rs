//! Occurrence identities come from source lookup, including private types
//! and two qualified types with the same final spelling.
mod common;
use cinch::interface::{Iface, ResolvedScheme};

#[test]
fn resolved_record_contracts_keep_defining_fields_and_erasure() {
    let dir = common::project("record_nominals", &[("Records.cinch", r#"
export Packet, keep, secret-api

data Packet = {
  count: Nat,
  erased witness: count == count,
  marker: Int,

}
data Secret = {
  payload: Int,

}
keep: Packet -> Packet
keep x = x

secret-api: Secret -> Secret
secret-api x = x
"#)]);
    common::check(&dir, "Records.cinch").expect("check record fixture");
    let interface = common::project_interface(&dir, "Records.cinch", "Records");
    let packet = interface.exports.types.iter().find(|row| row.name == "Packet").unwrap();
    assert_eq!(packet.kind, "record");
    assert_eq!(packet.fields, ["count", "witness", "marker"]);
    assert_eq!(packet.ctors.len(), 1);
    let ctor = &packet.ctors[0];
    assert_eq!(ctor.symbol, "Records.Packet");
    assert_eq!(ctor.erased, [false, true, false]);
    let resolved_ctor = ctor.resolved.as_ref().expect("checked record constructor");
    assert!(resolved_ctor.scheme.contains("count: Nat"), "{}", resolved_ctor.scheme);
    assert!(resolved_ctor.scheme.contains("count == count"), "{}", resolved_ctor.scheme);
    assert_eq!(resolved_ctor.nominals[0].identity, "Records.Packet");
    for (name, owner) in [("keep", "Records.Packet"), ("secret-api", "Records.Secret")] {
        let value = interface.exports.values.iter().find(|row| row.name == name).unwrap();
        let resolved = value.resolved.as_ref().expect("checked record value scheme");
        assert_eq!(resolved.nominals.len(), 1);
        let nominal = &resolved.nominals[0];
        assert_eq!(nominal.identity, owner);
        assert_eq!(nominal.constructors.as_deref(), Some([owner.to_owned()].as_slice()));
    }
    assert!(interface.exports.types.iter().all(|row| row.identity != "Records.Secret"));
    common::cleanup(&dir);
}

#[test]
fn resolved_schemes_preserve_definition_sites_and_private_contracts() {
    let dir = common::project("interface_nominals", &[
        ("A.cinch", "export Token, Mk, keep, secret-api, Box, Boxed\ndata Token\n  | Mk: Token\ndata HiddenToken\n  | Hide: Int -> HiddenToken\ndata Box a\n  | Boxed: a -> Box a\nkeep: Token -> Token\nkeep x = x\nsecret-api: HiddenToken -> HiddenToken\nsecret-api x = x\n"),
        ("B.cinch", "data Token\n  | Mk: Token\n"),
        ("Facade.cinch", "import A (Token as Label, Mk as Make, keep as use, secret-api as opaque-use, Box as Container, Boxed as Pack)\nexport Label, Make, use, opaque-use, Container, Pack\n"),
        ("Main.cinch", "import A\nimport B as Other\nimport Facade (use as call)\npair: a/Token -> Other/Token -> (a/Token, Other/Token)\npair x y = (x, y)\nmain: Int\nmain = 0\n"),
    ]);
    common::check(&dir, "Main.cinch").expect("check nominal fixture");
    let read = |name: &str| common::project_interface(&dir, "Main.cinch", name);
    let a = read("A");
    let facade = read("Facade");
    let main = read("Main");
    let get = |iface: &Iface, name: &str| -> ResolvedScheme {
        iface.exports.values.iter().find(|v| v.name == name).unwrap().resolved.clone().expect("resolved pure scheme")
    };
    assert_eq!(get(&facade, "use"), get(&a, "keep"));
    let both = get(&main, "pair");
    assert_eq!(both.nominals.iter().map(|n| n.identity.as_str()).collect::<Vec<_>>(), ["A.Token", "B.Token"]);
    assert!(both.scheme.contains("A.Token") && both.scheme.contains("B.Token"), "{}", both.scheme);
    let hidden = get(&facade, "opaque-use");
    assert_eq!(hidden.nominals[0].identity, "A.HiddenToken");
    assert_eq!(hidden.nominals[0].constructors.as_deref(), Some(["A.Hide".to_string()].as_slice()));
    assert!(facade.exports.types.iter().all(|t| t.identity != "A.HiddenToken"));
    let container = facade.exports.types.iter().find(|t| t.name == "Container").unwrap();
    let pack = &container.ctors[0];
    assert_eq!(pack.symbol, "A.Boxed");
    let resolved = pack.resolved.as_ref().expect("resolved constructor");
    assert!(resolved.scheme.contains("forall (a :: Type)."), "{}", resolved.scheme);
    assert!(resolved.scheme.contains("A.Box"));
    assert_eq!(resolved.nominals[0].constructors.as_deref(), Some(["A.Boxed".to_string()].as_slice()));
    let mut changed = facade.clone();
    changed.exports.values.iter_mut().find(|v| v.name == "use").unwrap().resolved.as_mut().unwrap().nominals[0].identity = "B.Token".into();
    assert_ne!(changed.iface_hash(), facade.iface_hash());
    assert_eq!(read("Facade").to_json(), facade.to_json());
    let mut malformed = facade.clone();
    let resolved = malformed.exports.values.iter_mut().find(|v| v.name == "use").unwrap().resolved.as_mut().unwrap();
    resolved.nominals.push(resolved.nominals[0].clone());
    assert!(Iface::from_json(&malformed.to_json()).is_err(), "duplicate nominal contracts are malformed");
    let mut malformed = facade.clone();
    malformed.exports.values.iter_mut().find(|v| v.name == "use").unwrap().resolved.as_mut().unwrap().nominals[0].constructors = None;
    assert!(Iface::from_json(&malformed.to_json()).is_err(), "data needs its complete constructor identities");
    assert!(Iface::from_json(&facade.to_json().replace(
        &format!("\"schema\":{}", cinch::interface::SCHEMA_VERSION), "\"schema\":4")).is_err());
    common::cleanup(&dir);
}
