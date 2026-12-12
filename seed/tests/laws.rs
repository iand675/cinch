//! Class `law` declarations as citable `justify` axioms (primitive
//! operations and inline target IR specification section 5): the
//! shipped classes state their equations, instances are checked against
//! them sample-wise where the machinery can decide it, a law-breaking
//! instance is rejected naming the law, and a sampled law is never
//! sufficient evidence for a kernel proof or optimizer rule.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use common::source_frontend::{check_source_interfaces, check_sources};
use std::path::PathBuf;

/// The law-abiding instance fixture: a concrete carrier whose `<>`
/// obeys `Semigroup.assoc`.
const LAWS: &str = include_str!("fixtures/prim/laws.cinch");

/// Assert that checking the program fails with a message containing
/// `needle`.
fn expect_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, "Main.cinch") {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

/// Write one source to a fresh temporary project and return its
/// directory.
fn write_project(name: &str, src: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch-laws-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project");
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    dir
}

/// The artifact manifest of one checked source.
fn manifest_of(name: &str, src: &str) -> String {
    let dir = write_project(name, src);
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .unwrap_or_else(|e| panic!("{name}: check run failed: {e}"));
    std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .unwrap_or_else(|e| panic!("{name}: manifest missing: {e}"))
}

use cinch::driver::Mode;

// ------------------------------------- the shipped classes' equations

#[test]
fn mathematical_law_samples_use_the_checked_numeric_representation() {
    let bad = r#"import algebra/semigroup
import algebra/monoid
data Ticket
  | Ticket: Nat -> Ticket
instance Semigroup_Ticket: Semigroup Ticket
  (<>) x y = case x of Ticket a -> case y of Ticket b -> Ticket (a + b)
instance Monoid_Ticket: Monoid Ticket
  mempty = Ticket 1
main: Int
main = 0
"#;
    expect_err("nat-law-counterexample.cinch", bad, "breaks class law `Monoid.left-unit`");

    let lawful = bad.replace("mempty = Ticket 1", "mempty = Ticket 0");
    let interfaces = check_source_interfaces(&lawful, "Main.cinch").unwrap();
    let main = interfaces.iter().find(|iface| iface.module == "Main").unwrap();
    let observations: Vec<_> = main.laws.iter().map(|law| (law.law.as_str(), law.status.as_str())).collect();
    assert!(observations.contains(&("assoc", "checked (8 samples)")));
    assert!(observations.contains(&("left-unit", "checked (2 samples)")));
    assert!(observations.contains(&("right-unit", "checked (2 samples)")));
}

#[test]
fn mathematical_law_indices_promote_integer_literals() {
    let source = r#"signature Keep a
  keep-value: a -> a
  law plus-zero: (n: Nat) -> Eq (n + 0) n
  law self-difference: (n: Int) -> Eq (n - n) 0
instance KeepBool: Keep Bool
  keep-value value = value
main: Int
main = 0
"#;
    let interfaces = check_source_interfaces(source, "Main.cinch").unwrap();
    let main = interfaces.iter().find(|iface| iface.module == "Main").unwrap();
    assert_eq!(main.laws.len(), 2);
    assert!(main.laws.iter().all(|law| law.status == "checked (3 samples)"), "{:?}", main.laws);
    expect_err("wrong-nat-law-index.cinch", &source.replace("Eq (n + 0)", "Eq (n + 1)"),
        "instance `Main.KeepBool` breaks class law `Keep.plus-zero`");
}

#[test]
fn checked_class_laws_travel_with_the_defining_interfaces() {
    use cinch::interface::{verify_chain, Iface};

    let source = "import data/ordering\nmain: Int\nmain = 0\n";
    let interfaces = check_source_interfaces(source, "portable-laws.cinch").unwrap();
    verify_chain(&interfaces).unwrap();
    for (module, class, names) in [
        ("algebra/semigroup", "Semigroup", &["assoc"][..]),
        ("algebra/monoid", "Monoid", &["left-unit", "right-unit"][..]),
        ("category/functor", "Functor", &["map-identity", "map-compose"][..]),
    ] {
        let owner = interfaces.iter().find(|iface| iface.module == module).unwrap();
        let readback = Iface::from_json(&owner.to_json()).unwrap();
        let id = format!("{module}.{class}");
        let signature = readback.exports.signatures.iter().find(|row| row.identity == id).unwrap();
        assert_eq!(signature.laws.iter().map(|law| law.name.as_str()).collect::<Vec<_>>(), names);
        for law in &signature.laws {
            let syntax = law.syntax_json().unwrap_or_else(|| panic!("{id}.{} must be portable", law.name));
            assert!(syntax.contains("LawEquation"), "{id}.{}: {syntax}", law.name);
        }
    }
}

#[test]
fn class_laws_state_the_equations() {
    // Each shipped law cites by identity and justifies the rule that
    // states its own equation: `Semigroup.assoc` proves association,
    // `Monoid.left-unit` proves the left unit, `Functor.map-identity`
    // proves the identity law (the equations of the P25-approved law
    // layer).
    let src = r#"
import algebra/semigroup
import algebra/monoid
import category/functor
import function/combinators


rewrite assocRule forall (x: U32) (y: U32) (z: U32). (sg: Semigroup U32) where
  match ((x <> y) <> z)
  replace (x <> (y <> z))
  justify semigroup/assoc x y z

rewrite leftUnitRule forall (x: U32). (sg: Semigroup U32, mo: Monoid U32) where
  match (mempty <> x)
  replace x
  justify monoid/left-unit x

rewrite mapIdentityRule forall (x: List U32). (fu: Functor List) where
  match (map identity x)
  replace x
  justify functor/map-identity x
"#;
    check_sources(src, "cite").expect("every shipped law proves its own equation");

    // A rule claiming a different equation is not proved by the law.
    expect_err(
        "cite-fail",
        r#"
import algebra/semigroup


rewrite wrongRule forall (x: U32) (y: U32). (sg: Semigroup U32) where
  match ((x <> y) <> y)
  replace (x <> y)
  justify semigroup/assoc x y y
"#,
        "justification does not prove",
    );
}

// --------------------------------------------- sample-wise checking

#[test]
fn law_abiding_instance_passes_sample_wise() {
    // The fixture's `Semigroup Box` instance obeys `Semigroup.assoc`:
    // the checked interface reports the result for that exact instance.
    let dir = write_project("law-pass", LAWS);
    let interfaces = common::check_interfaces(&dir, "Main.cinch").expect("check the lawful instance");
    let owner = interfaces.iter().find(|iface| iface.module == "Main").expect("checked Main");
    assert!(owner.laws.iter().any(|row| {
        row.instance == "Main.Semigroup_Box"
            && row.class == "algebra/semigroup.Semigroup"
            && row.law == "assoc"
            && row.status == "checked (8 samples)"
    }), "{:?}", owner.laws);
    common::cleanup(&dir);
}

#[test]
fn law_breaking_instance_is_rejected_naming_the_law() {
    // Subtraction is not associative: the sample-wise check finds a
    // counterexample and rejects the instance, naming the law.
    expect_err(
        "law-break",
        r#"
import algebra/semigroup

data Box
  | Box: U32 -> Box

instance Semigroup_Box: Semigroup Box
  (<>) x y = case x of
    Box a -> case y of
      Box b -> Box (wrapping-sub-u32 a b)

main: Int
main = 0
"#,
        "Semigroup.assoc",
    );
}

// ------------------------------------- citation and assumption tiers

#[test]
fn sampled_laws_cannot_be_promoted_to_proofs_or_optimizer_rules() {
    // The samples 0, 1 and 2 satisfy this law. Six is a counterexample.
    let source = r#"signature Claim a
  val: a -> Nat
  law bound: (x: a) -> Eq (val x) 0
instance ClaimNat: Claim Nat
  val n = if n < 3 then 0 else 1
main: Int
main = if val (6: Nat) == 1 then 42 else 1
"#;
    assert_eq!(common::source_frontend::run_source(source).unwrap(), 42);
    for attr in ["", "#[rewrite]\n", "#[simp]\n"] {
        let claim = format!("{source}\n{attr}proof collapse: (n: Nat) -> val n == 0\ncollapse n = Claim/bound n\n");
        expect_err("sampled-law", &claim, "a signature law is not a checked proof");
    }
}

#[test]
fn imported_tactic_lemmas_need_checked_evidence() {
    let source = r#"module Lib
  signature Claim a
    val: a -> Nat
    law bound: (x: a) -> Eq (val x) 0
  instance ClaimNat: Claim Nat
    val n = if n < 3 then 0 else 1
  proof flip-twice: (b: Bool) -> not (not b) == b
  flip-twice b = not-not b
module Main
  import Lib
  proof use-flip: (b: Bool) -> not (not b) == b
  use-flip b = by rw [Lib/flip-twice]
"#;
    check_sources(source, "Main.cinch").expect("a checked imported equality is admissible");
    for tactic in ["rw", "simp"] {
        let claim = format!("{source}\n  proof collapse: (n: Nat) -> val n == 0\n  collapse n = by {{ {tactic} [Claim/bound]; refl }}\n");
        expect_err("imported-law", &claim, "a signature law is not a checked proof");
    }
}

#[test]
fn rewrite_equations_retain_generic_instantiations_and_explicit_annotations() {
    let source = r#"echo: forall a. a -> a
echo value = value
through: (Int -> Int) -> Int -> Int
through function value = function value
signature EchoEquations
  sameWord: (x: U32) -> Eq (echo x) (echo x)
  sameInteger: (x: Int) -> Eq (echo x) (echo x)
  sameLambda: (x: Int) -> Eq (through (\y -> echo y) x) (through (\y -> echo y) x)
rewrite wordEcho forall (x: U32). where
  match (echo: U32 -> U32) (x: U32)
  replace echo x
  justify EchoEquations.sameWord x
rewrite integerEcho forall (x: Int). where
  match (echo: Int -> Int) (x: Int)
  replace echo x
  justify EchoEquations.sameInteger x
rewrite lambdaEcho forall (x: Int). where
  match through (\y -> echo y) x
  replace through (\y -> echo y) x
  justify EchoEquations.sameLambda x
main: Int
main = 42
"#;
    check_sources(source, "annotated-generic-rewrites.cinch")
        .expect("both instantiations preserve their checked equation and annotations");
    for (name, before, after) in [
        ("different-word-equation", "replace echo x\n    justify EchoEquations.sameWord", "replace echo 1\n    justify EchoEquations.sameWord"),
        ("different-integer-equation", "replace echo x\n    justify EchoEquations.sameInteger", "replace echo 1\n    justify EchoEquations.sameInteger"),
        ("different-lambda-equation", "replace through (\\y -> echo y) x", "replace through (\\y -> echo 1) x"),
    ] {
        let wrong = source.replace(before, after);
        assert_ne!(wrong, source, "the refusal fixture must change its equation");
        expect_err(name, &wrong, "justification does not prove");
    }
}

const UNBOXED_FLIP: &str = r#"#[repr(unboxed)]
data Flag
  | Flagged: Bool -> Flag

signature Flip a
  flipValue: a -> a
  law involution: (x: a) -> Eq (flipValue (flipValue x)) x

instance FlipBool: Flip Bool
  flipValue x = x

instance FlipFlag: Flip Flag
  flipValue (Flagged x) = Flagged (not x)

applyFlip: forall a. (d: Flip a) => a -> a
applyFlip x = flipValue x

main: Int
main = case applyFlip (Flagged False) of
  Flagged x -> if x && not (applyFlip False) then 0 else 1
"#;

#[test]
fn unboxed_wrapper_selects_its_own_dictionary_and_checks_its_law() {
    assert_eq!(common::source_frontend::run_source(UNBOXED_FLIP).unwrap(), 0);
    let interfaces = check_source_interfaces(UNBOXED_FLIP, "Main.cinch").unwrap();
    let main = interfaces.iter().find(|i| i.module == "Main").unwrap();
    for instance in ["Main.FlipBool", "Main.FlipFlag"] {
        assert!(main.laws.iter().any(|l| l.instance == instance && l.law == "involution"
            && l.status == "checked (2 samples)"), "{:?}", main.laws);
    }
    expect_err("broken-wrapper-law.cinch", &UNBOXED_FLIP.replace("Flagged (not x)", "Flagged True"),
        "instance `Main.FlipFlag` breaks class law");
}

#[test]
fn unboxed_wrapper_requires_its_own_instance_and_proof_evidence() {
    let missing = UNBOXED_FLIP
        .replace("instance FlipFlag:", "named instance FlipFlag:")
        .replace("main = case", "main = with (chosen = FlipBool) in case");
    expect_err("missing-wrapper-instance.cinch", &missing, "no instance for Flip Flag");

    let proofs = r#"
acceptFlag: (f: Flag) -> Eq f f -> Int
acceptFlag _ _ = 1

forward: (b: Bool) -> Eq (Flagged b) (Flagged b) -> Int
forward b h = acceptFlag (Flagged b) h
"#;
    let good = format!("{UNBOXED_FLIP}{proofs}");
    check_sources(&good, "wrapper-proof.cinch").unwrap();
    let wrong = good.replace("-> Eq (Flagged b) (Flagged b) ->", "-> Eq b b ->");
    expect_err("payload-proof.cinch", &wrong, "index mismatch");
}

#[test]
fn unpacked_record_laws_use_the_record_instance() {
    let source = r#"data Pair
  | BitsOf: Bool -> Bool -> Pair

data Switch = {
  #[unpack] bits: Pair,

}
signature Toggle a
  toggle: a -> a
  law involution: (x: a) -> Eq (toggle (toggle x)) x

instance ToggleSwitch: Toggle Switch
  toggle (Switch (BitsOf a b)) = Switch (BitsOf (not a) b)
"#;
    let ifaces = check_source_interfaces(source, "Main.cinch").unwrap();
    let main = ifaces.iter().find(|i| i.module == "Main").unwrap();
    let layout = main.layouts.iter().find(|layout| layout.name == "Switch").unwrap();
    assert_eq!(layout.repr, "unpack(bits)");
    assert!(main.laws.iter().any(|l| l.instance == "Main.ToggleSwitch"
        && l.law == "involution" && l.status == "checked (3 samples)"), "{:?}", main.laws);
    let broken = source.replace("BitsOf (not a) b", "BitsOf True b");
    expect_err("broken-unpack", &broken, "instance `Main.ToggleSwitch` breaks class law");
}
