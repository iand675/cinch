//! Checked anonymous predicates retain computational argument identity.
mod common;
use cinch::interface::Iface;
const DEFINITION: &str = "import algebra/arithmetic (NonZero)
export bounded, under, identity, positive, require-positive, below-zero, argument-only, collide, by-positive, fixed
bounded: (limit: Nat) -> { out: Nat | out <= limit }
bounded limit = (0: Nat)
under: (limit: Nat) -> { out: Nat | limit >= out }
under limit = (0: Nat)
identity: (x: Nat) -> { out: Nat | out == x }
identity x = x
positive: { n: Nat | NonZero n }
positive = (1: Nat)
require-positive: { n: Nat | n > 0 } -> Nat
require-positive n = n
below-zero: { n: Int | n < 0 }
below-zero = (-1: Int)
argument-only: (limit >= 0) => (limit: Nat) -> Nat
argument-only limit = (0: Nat)
collide: (cinch-result: Nat) -> { out: Nat | out == cinch-result }
collide cinch-result = cinch-result
by-positive: (d: NonZero Nat) -> { r: Nat | r < d }
by-positive d = (0: Nat)
fixed: { n: I64 | n >= 0 }
fixed = (1: I64)
";
const FACADE: &str = "import A (bounded as bound, under, identity, positive as pos, require-positive as need, below-zero, argument-only, collide, by-positive, fixed)\nexport bound, under, identity, pos, need, below-zero, argument-only, collide, by-positive, fixed\n";
fn producer() -> std::path::PathBuf {
    let dir = common::project("anonymous_contract_producer", &[
        ("A.cinch", DEFINITION), ("Facade.cinch", FACADE),
        ("Main.cinch", "import Facade\nimport data/bytes\nmain: Int\nmain = 0\n"),
    ]);
    common::check(&dir, "Main.cinch").expect("check real anonymous refinement definitions");
    dir
}

#[test]
fn checked_anonymous_contracts_survive_facades() {
    let dir = producer();
    let read = |name: &str| common::project_interface(&dir, "Main.cinch", name);
    let a = read("A"); let facade = read("Facade");
    let get = |iface: &Iface, name: &str| iface.exports.values.iter().find(|v| v.name == name).unwrap().resolved.clone();
    for (original, alias) in [("bounded", "bound"), ("under", "under"), ("identity", "identity"), ("positive", "pos"), ("require-positive", "need"), ("below-zero", "below-zero"), ("argument-only", "argument-only"), ("collide", "collide"), ("by-positive", "by-positive")] {
        let defining = get(&a, original).expect(original);
        assert_eq!(get(&facade, alias), Some(defining.clone()), "{original}: defining scheme changed through facade");
        assert!(!defining.scheme.contains('$'), "internal binder leaked: {}", defining.scheme);
    }
    let bounded = get(&facade, "bound").unwrap();
    assert!(bounded.scheme.contains("cinch-result <= limit"), "{}", bounded.scheme);
    assert!(get(&facade, "under").unwrap().scheme.contains("limit >= cinch-result"));
    assert!(get(&facade, "pos").unwrap().scheme.contains("NonZero cinch-result"));
    assert!(get(&facade, "collide").unwrap().scheme.contains("cinch-result-r == cinch-result"));
    let argument_only = get(&facade, "argument-only").unwrap();
    assert!(argument_only.scheme.contains("limit >= 0") && !argument_only.scheme.contains("cinch-result"));
    let fixed = get(&a, "fixed").expect("checked machine-value comparisons retain their actual carrier");
    assert!(fixed.scheme.contains("I64") && fixed.scheme.contains(">= 0"), "{}", fixed.scheme);
    let natural = read("data/nat");
    let remainder = get(&natural, "nat-rem").expect("real checked remainder result closes its refined argument");
    assert!(remainder.scheme.contains("cinch-result < d") && remainder.scheme.contains("algebra/arithmetic.NonZero Nat"), "{}", remainder.scheme);
    assert!(remainder.nominals.iter().any(|row| row.identity == "algebra/arithmetic.NonZero" && row.refinement.is_some()));
    let bytes = read("data/bytes");
    let allocated = get(&bytes, "bytes-new").expect("checked byte-length primitive closes the allocation promise");
    assert_eq!(allocated.scheme, "((n: Nat) -> { cinch-result: Bytes | (b.bytesLen cinch-result) == n })");
    assert!(allocated.nominals.is_empty(), "kernel observation must not invent a nominal type");
    let mut changed = facade.clone();
    changed.exports.values.iter_mut().find(|v| v.name == "bound").unwrap().resolved.as_mut().unwrap().scheme = bounded.scheme.replace(" <= ", " < ");
    assert_ne!(changed.iface_hash(), facade.iface_hash());
    assert_eq!(Iface::from_json(&facade.to_json()).unwrap(), facade);
    common::cleanup(&dir);
}

#[test]
fn an_argument_only_predicate_cannot_be_a_result_contract() {
    let dir = common::project("argument_only_result", &[
        ("Main.cinch", "bad: (limit: Nat) -> { out: Nat | limit >= 0 }\nbad limit = (0: Nat)\nmain: Int\nmain = 0\n"),
    ]);
    let error = common::check_diagnostics(&dir, "Main.cinch").unwrap_err();
    assert!(error.contains("must mention the refined binder"), "{error}");
    common::cleanup(&dir);
}
