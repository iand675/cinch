//! Real source consumers for typed-Core native plugins and scoped law evidence.
//! The same target runs through the seed or the configured staged frontend.
mod common;

use serde_json::Value;
use std::{path::PathBuf, process::{Command, Output}};

const FINITE: &str = include_str!("../prelude/Data/Finite.cinch");
const COMMUTATIVE: &str = include_str!("../prelude/Algebra/Commutative.cinch");
const PROPERTY: &str = include_str!("../prelude/Effect/Test/Property.cinch");
const MUTATE: &str = include_str!("../prelude/Effect/Test/Mutate.cinch");

struct Fixture { directory: PathBuf }
impl Fixture {
    fn new(tag: &str, source: &str) -> Self {
        Self::with_commutative(tag, source, COMMUTATIVE)
    }
    fn with_commutative(tag: &str, source: &str, commutative: &str) -> Self {
        Self { directory: common::project(tag, &[
            ("Data.Finite.cinch", FINITE),
            ("Algebra.Commutative.cinch", commutative),
            ("Effect.Test.Property.cinch", PROPERTY),
            ("Effect.Test.Mutate.cinch", MUTATE),
            ("Main.cinch", source),
        ]) }
    }
    fn check(&self) -> Result<(), String> {
        common::drive_with_profile(cinch::driver::Mode::Check, cinch::check::StageMode::Refresh,
            &self.directory, "Main.cinch", None, &cinch::core::TargetProfile::native()).map(|_| ())
    }
    fn run(&self) -> Result<i32, String> {
        common::drive_with_profile(cinch::driver::Mode::Run, cinch::check::StageMode::Refresh,
            &self.directory, "Main.cinch", None, &cinch::core::TargetProfile::native())
    }
    fn mutate(&self, extra: &[&str]) -> Output {
        let compiler = std::env::var_os("CINCH_TEST_COMPILER").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_cinch")));
        Command::new(compiler).current_dir(&self.directory)
            .args(["mutate", "--verify", "--json"]).args(extra)
            .arg(self.directory.join("Main.cinch")).output().expect("execute actual selected mutation compiler")
    }
}
impl Drop for Fixture { fn drop(&mut self) { common::cleanup(&self.directory); } }
fn output_text(output: &Output) -> String {
    format!("stdout:\n{}\nstderr:\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}
fn report(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("invalid actual mutation JSON: {error}\n{}", output_text(output)))
}
fn count(report: &Value, key: &str) -> u64 { report[key].as_u64().unwrap_or_else(|| panic!("missing {key} counter: {report}")) }

const DROP_PLUGIN: &str = r#"
module TypedPlugins where
  import Data.Bool
  import Data.List
  import Data.Machine
  import Effect.Test.Mutate
  export drop-right
  #[mutator]
  drop-right :: MutateCtx -> CoreExpr -> List Mutant
  drop-right _ expression = case (expression, core-value wrapping-add-u8) of
    (CCall _ (CGlobal _ actual) [a, _], CGlobal _ expected) ->
      if symbol-equal actual expected then [mutant "drop checked u8 increment" a] else []
    _ -> []
"#;

#[test]
fn typed_plugin_uses_resolved_operator_and_native_proof_observes_mutation() {
    let source = format!("{DROP_PLUGIN}\n{}", r#"
module TypedTarget where
  import Data.Bool
  import Data.Machine
  import TypedPlugins as Native
  #[check_mutations(mutators = [Native.drop-right])]
  bump :: U8 -> U8
  bump x = wrapping-add-u8 x 1
  proof bump-changes :: (x :: U8) -> Eq (ne-u8 (bump x) x) True
  proof bump-changes x = by bv_decide
  main :: Unit -> Int
  main _ = 0
"#);
    let fixture = Fixture::new("typed-native-proof", &source);
    fixture.check().expect("real native plugin candidate must be killed by the stated proof");
    let result = fixture.mutate(&["--fn", "bump"]);
    assert!(result.status.success(), "{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "total"), 1);
    assert_eq!(count(&document, "killed"), 1);
    assert_eq!(count(&document, "survived"), 0);
}

#[test]
fn unrelated_same_spelling_operator_does_not_match_defining_identity() {
    let source = format!("{DROP_PLUGIN}\n{}", r#"
module OtherOps where
  import Data.Machine
  export wrapping-add-u8
  wrapping-add-u8 :: U8 -> U8 -> U8
  wrapping-add-u8 a _ = a
module IdentityTarget where
  import Data.Machine
  import OtherOps as Shadow
  import TypedPlugins as Native
  #[check_mutations(mutators = [Native.drop-right])]
  keep :: U8 -> U8 -> U8
  keep a b = Shadow.wrapping-add-u8 a b
  main :: Unit -> Int
  main _ = 0
"#);
    let fixture = Fixture::new("typed-defining-identity", &source);
    fixture.check().expect("same source spelling in another module is not the selected operator");
    let result = fixture.mutate(&["--fn", "keep"]);
    assert!(result.status.success(), "{}", output_text(&result));
    assert_eq!(count(&report(&result), "total"), 0);
}

#[test]
fn aliased_plugin_identifier_does_not_select_same_named_foreign_plugin() {
    let fixture = Fixture::new("typed-plugin-alias", r#"
module First where
  import Data.List
  import Effect.Test.Mutate
  export choose
  #[mutator]
  choose :: MutateCtx -> CoreExpr -> List Mutant
  choose _ expression = case expression of
    CIf _ _ yes _ -> [mutant "first defining plugin" yes]
    _ -> []
module Second where
  import Data.List
  import Effect.Test.Mutate
  export choose
  #[mutator]
  choose :: MutateCtx -> CoreExpr -> List Mutant
  choose _ expression = case expression of
    CIf _ _ _ no -> [mutant "second defining plugin" no]
    _ -> []
module AliasTarget where
  import Data.Bool
  import First as Chosen
  import Second as Unchosen
  #[check_mutations(mutators = [Chosen.choose])]
  subject :: Bool -> Int
  subject condition = if condition then 1 else 0
  main :: Unit -> Int
  main _ = 0
"#);
    let error = fixture.check().expect_err("the selected plugin produces a real surviving mutant");
    assert!(error.contains("first defining plugin"), "{error}");
    assert!(!error.contains("second defining plugin"), "{error}");
    let result = fixture.mutate(&["--fn", "subject"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    assert_eq!(count(&report(&result), "survived"), 1);
}

const CARRIER_DECLARATIONS: &str = r#"
module CarrierLaws where
  import Algebra.Semigroup
  import Algebra.Commutative
  import Data.Bool
  import Data.Finite
  import Data.List
  import Effect.Test.Mutate
  import Effect.Test.Mutate as Laws
  export Choice, Low, High, Other, Left, Right, certified, uncertified, law-sensitive-swap
  data Choice where
    Low :: Choice
    High :: Choice
  data Other where
    Left :: Other
    Right :: Other
  implicit instance Finite_Choice :: Finite Choice where
    enumerate _ = [Low, High]
  implicit instance Finite_Other :: Finite Other where
    enumerate _ = [Left, Right]
  implicit instance Semigroup_Choice :: Semigroup Choice where
    (<>) a b = case a of Low -> b; High -> High
  implicit instance Commutative_Choice :: Commutative Choice where
    comm-witness _ = ()
  implicit instance Idempotent_Choice :: Idempotent Choice where
    idempotent-witness _ = ()
  implicit instance Semigroup_Other :: Semigroup Other where
    (<>) a _ = a
  #[mutator]
  law-sensitive-swap :: MutateCtx -> CoreExpr -> List Mutant
  law-sensitive-swap ctx expression = case expression of
    CCall ty fn [a, b] ->
      if ctx-has-law ctx Laws.commutative-law expression then []
      else [mutant "no universal law for this carrier and operator" (CCall ty fn [b, a])]
    _ -> []
  certified :: Choice -> Choice -> Choice
  certified a b = a <> b
  uncertified :: Other -> Other -> Other
  uncertified a b = a <> b
"#;

#[test]
fn exhaustive_carrier_law_filters_only_its_resolved_operator_and_type() {
    let source = format!("{CARRIER_DECLARATIONS}\n{}", r#"
module LawTarget where
  import CarrierLaws (Choice, Other, certified, uncertified)
  import CarrierLaws as Domain
  #[check_mutations(mutators = [Domain.law-sensitive-swap])]
  good :: Choice -> Choice -> Choice
  good a b = certified a b
  main :: Unit -> Int
  main _ = 0
"#);
    // Mutate the actual semigroup implementation use, not an unrelated wrapper.
    let fixture = Fixture::new("typed-law-carrier-isolation", &source);
    let good = fixture.mutate(&["--fn", "CarrierLaws.certified", "--mutators", "CarrierLaws.law-sensitive-swap"]);
    assert!(good.status.success(), "{}", output_text(&good));
    assert_eq!(count(&report(&good), "total"), 0, "complete finite proof must suppress this exact swap");
    let bad = fixture.mutate(&["--fn", "CarrierLaws.uncertified", "--mutators", "CarrierLaws.law-sensitive-swap"]);
    assert!(!bad.status.success(), "{}", output_text(&bad));
    assert_eq!(count(&report(&bad), "survived"), 1, "Choice's evidence must not certify Other's left projection");
}

fn carrier_law_assumption_fixture(tag: &str, witness: &str, declarations: &str) -> Fixture {
    let original = "    (<>) a b = case a of Low -> b; High -> High";
    assert_eq!(CARRIER_DECLARATIONS.matches(original).count(), 1);
    let body = format!("    (<>) a b = case MkLawMark ({witness}) of\n      MkLawMark _ -> case a of Low -> b; High -> High");
    let source = format!("{}\n  data LawMark where\n    MkLawMark :: Eq Low High -> LawMark\n{declarations}\nmodule LawTarget where\n  main :: Unit -> Int\n  main _ = 0\n", CARRIER_DECLARATIONS.replace(original, &body));
    Fixture::new(tag, &source)
}

#[test]
fn selected_proof_todo_is_not_finite_carrier_law_evidence() {
    let fixture = carrier_law_assumption_fixture("typed-law-selected-todo", "by todo \"not a universal law proof\"", "");
    let output = fixture.mutate(&["--fn", "CarrierLaws.certified", "--mutators", "CarrierLaws.law-sensitive-swap"]);
    assert!(!output.status.success(), "{}", output_text(&output));
    let report = report(&output);
    assert_eq!(count(&report, "total"), 1, "assumed evidence must not remove the checked swap");
    assert_eq!(count(&report, "survived"), 1);
}

#[test]
fn named_proof_todo_is_not_finite_carrier_law_evidence() {
    let fixture = carrier_law_assumption_fixture("typed-law-named-todo", "pending-proof", "  proof pending-proof :: Eq Low High\n  proof pending-proof = by todo \"explicitly assumed, not verified\"");
    let output = fixture.mutate(&["--fn", "CarrierLaws.certified", "--mutators", "CarrierLaws.law-sensitive-swap"]);
    assert!(!output.status.success(), "{}", output_text(&output));
    let report = report(&output);
    assert_eq!(count(&report, "total"), 1, "resolved erased proof dependencies retain their assumed status");
    assert_eq!(count(&report, "survived"), 1);
}

#[test]
fn unrelated_proof_todo_does_not_suppress_finite_carrier_law() {
    let source = format!("{CARRIER_DECLARATIONS}\n  proof unrelated :: Eq Low High\n  proof unrelated = by todo \"not used by the selected dictionary\"\nmodule LawTarget where\n  main :: Unit -> Int\n  main _ = 0\n");
    let fixture = Fixture::new("typed-law-unrelated-todo", &source);
    let output = fixture.mutate(&["--fn", "CarrierLaws.certified", "--mutators", "CarrierLaws.law-sensitive-swap"]);
    assert!(output.status.success(), "{}", output_text(&output));
    assert_eq!(count(&report(&output), "total"), 0, "an unrelated assumed proof is not a blanket law ban");
}

#[test]
fn bounded_samples_of_an_unbounded_carrier_never_become_equivalence_evidence() {
    let fixture = Fixture::new("typed-law-unbounded", r#"
module InfiniteCarrier where
  import Algebra.Semigroup
  import Algebra.Commutative
  import Data.Int
  import Effect.Test.Mutate
  import Effect.Test.Property
  data Infinite where
    Wrap :: Int -> Infinite
  implicit instance Sample_Infinite :: Sample Infinite where
    sample = gen-map Wrap (gen-int 100)
  implicit instance Semigroup_Infinite :: Semigroup Infinite where
    (<>) _ _ = Wrap 0
  implicit instance Commutative_Infinite :: Commutative Infinite where
    comm-witness _ = ()
  #[check_mutations(mutators = [swap-non-comm])]
  combine :: Infinite -> Infinite -> Infinite
  combine a b = a <> b
  main :: Unit -> Int
  main _ = 0
"#);
    let result = fixture.mutate(&["--fn", "combine"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "survived"), 1);
    assert_eq!(count(&document, "equivalent"), 0);
}

#[test]
fn checked_finite_associativity_uses_the_actual_carrier() {
    let source = format!("{CARRIER_DECLARATIONS}\n{}", r#"
module AssociationTarget where
  import Algebra.Semigroup
  import CarrierLaws (Choice)
  import Effect.Test.Mutate
  #[check_mutations(mutators = [rebracket-non-assoc])]
  combine :: Choice -> Choice -> Choice -> Choice
  combine a b c = (a <> b) <> c
  main :: Unit -> Int
  main _ = 0
"#);
    let fixture = Fixture::new("typed-law-association", &source);
    fixture.check().expect("complete finite associativity proof must justify this exact reassociation");
    let result = fixture.mutate(&["--fn", "combine"]);
    assert!(result.status.success(), "{}", output_text(&result));
    assert_eq!(count(&report(&result), "total"), 0);
}

#[test]
fn domain_perturb_finite_bridge_constructs_checked_nominal_siblings() {
    let fixture = Fixture::new("typed-domain-bridge", r#"
module ColourDomain where
  import Data.Bool
  import Data.Finite
  import Data.List
  import Data.Option
  import Effect.Test.Property
  import Effect.Test.Mutate
  import Relation.Eq
  export Colour, Red, Blue, flip-colour
  data Colour where
    Red :: Colour
    Blue :: Colour
  implicit instance Eq_Colour :: Eq Colour where
    (==) a b = case (a, b) of (Red, Red) -> True; (Blue, Blue) -> True; _ -> False
    (/=) a b = not (a == b)
  implicit instance Finite_Colour :: Finite Colour where
    enumerate _ = [Red, Blue]
  implicit instance MutateValue_Colour :: MutateValue Colour where
    perturb = perturb-finite
  decode :: CoreExpr -> Option Colour
  decode expression = case (expression, core-value Red, core-value Blue) of
    (CGlobal _ actual, CGlobal _ red, CGlobal _ blue) ->
      if symbol-equal actual red then Some Red else if symbol-equal actual blue then Some Blue else None
    _ -> None
  encode :: Colour -> CoreExpr
  encode colour = case colour of Red -> core-value Red; Blue -> core-value Blue
  #[mutator]
  flip-colour :: MutateCtx -> CoreExpr -> List Mutant
  flip-colour = mutate-values decode encode
module ColourTarget where
  import ColourDomain (Colour, Red)
  import ColourDomain as Domain
  #[check_mutations(mutators = [Domain.flip-colour])]
  initial :: Unit -> Colour
  initial _ = Red
  main :: Unit -> Int
  main _ = 0
"#);
    let result = fixture.mutate(&["--fn", "initial"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "total"), 1);
    assert_eq!(count(&document, "survived"), 1);
    assert_eq!(count(&document, "killed"), 0);
}

#[test]
fn invalid_scope_type_and_opaque_handles_are_reported_not_counted_killed() {
    for (tag, candidate, expected) in [
        ("local", "CLocal (core-type expression) 999999", "local"),
        ("opaque", "COpaque (core-type expression) 999999", "opaque"),
        ("type", "CBool False", "type"),
    ] {
        let source = format!(r#"
module InvalidCandidate where
  import Data.Bool
  import Data.List
  import Effect.Test.Mutate
  #[mutator]
  invalid :: MutateCtx -> CoreExpr -> List Mutant
  invalid _ expression = [mutant "invalid returned candidate" ({candidate})]
  #[check_mutations(mutators = [invalid])]
  subject :: Int -> Int
  subject x = x
  main :: Unit -> Int
  main _ = 0
"#);
        let fixture = Fixture::new(&format!("typed-invalid-{tag}"), &source);
        let error = fixture.check().expect_err("an invalid plugin candidate cannot kill a test");
        assert!(error.to_lowercase().contains(expected), "{tag}: {error}");
        let result = fixture.mutate(&["--fn", "subject"]);
        assert!(!result.status.success(), "{tag}: {}", output_text(&result));
        let text = output_text(&result);
        assert!(!text.contains("\"killed\":1"), "invalid candidate was fabricated as killed: {text}");
        assert!(text.to_lowercase().contains(expected), "{tag}: {text}");
    }
}

#[test]
fn effectful_conditional_branch_and_condition_replacements_are_not_counted_killed() {
    for (tag, replacement) in [
        ("branch-swap", "CIf ty condition no yes"),
        ("effectful-condition", "CIf ty no yes no"),
    ] {
        let source = format!(r#"
module UnsafeConditional where
  import Data.Bool
  import Data.List
  import Effect.Test.Mutate
  #[mutator]
  unsafe :: MutateCtx -> CoreExpr -> List Mutant
  unsafe _ expression = case expression of
    CIf ty condition yes no -> [mutant "must retain the actual checked effect branches" ({replacement})]
    _ -> []
module ConditionalTarget where
  import Data.Bool
  import UnsafeConditional
  loop :: Bool ->{{Diverge}} Bool
  loop condition = if condition then True else loop True
  main :: Unit -> Int
  main _ = 0
"#);
        let fixture = Fixture::new(&format!("typed-effectful-{tag}"), &source);
        let result = fixture.mutate(&["--fn", "ConditionalTarget.loop", "--mutators", "UnsafeConditional.unsafe"]);
        let text = output_text(&result);
        assert!(!result.status.success(), "{text}");
        assert!(text.contains("plugin cannot change evaluation of an effectful or opaque checked site")
            || text.contains("mutator changes strict effect evaluation"), "{text}");
        assert!(!text.contains("\"killed\":"), "unsupported effects must not produce a mutation score: {text}");
    }
}

#[test]
fn effectful_global_and_local_condition_calls_are_not_counted_killed() {
    for (tag, head) in [("global", "core-value probe"), ("local", "callback")] {
        let source = format!(r#"
module UnsafeConditionalCall where
  import Data.Bool
  import Data.List
  import Data.Machine
  import Effect.Test.Mutate
  export unsafe, probe, keep
  foreign import ccall "getpid" get-pid :: Unit ->{{IO}} I32
  probe :: Bool ->{{IO}} Bool
  probe flag = let pid = get-pid () in flag
  keep :: (Bool ->{{IO}} Bool) -> Bool
  keep _ = True
  #[mutator]
  unsafe :: MutateCtx -> CoreExpr -> List Mutant
  unsafe _ expression = case expression of
    CIf ty (CCall _ _ [callback]) yes no ->
      [mutant "condition must not invoke an effectful function value"
        (CIf ty (CCall CTBool ({head}) [CBool True]) yes no)]
    _ -> []
module ConditionalCallTarget where
  import Data.Bool
  import UnsafeConditionalCall
  subject :: (Bool ->{{IO}} Bool) ->{{IO}} Bool
  subject callback = if keep callback then probe True else False
  main :: Unit -> Int
  main _ = 0
"#);
        let fixture = Fixture::new(&format!("typed-effectful-condition-call-{tag}"), &source);
        fixture.check().unwrap_or_else(|error| panic!("{tag} baseline must typecheck: {error}"));
        let result = fixture.mutate(&["--fn", "ConditionalCallTarget.subject", "--mutators", "UnsafeConditionalCall.unsafe"]);
        let text = output_text(&result);
        assert!(!result.status.success(), "{tag}: {text}");
        assert!(text.contains("plugin candidate introduces an effectful call into a pure checked site")
            || text.contains("plugin cannot change evaluation of an effectful or opaque checked site")
            || text.contains("mutator changes strict effect evaluation"), "{tag}: {text}");
        assert!(!text.contains("\"killed\":") && !text.contains("\"total\":"),
            "unsupported {tag} call must not produce a mutation score: {text}");
    }
}

#[test]
fn unknown_plugin_alias_and_string_law_references_are_rejected() {
    let unknown = Fixture::new("typed-unknown-plugin", r#"
module UnknownPlugin where
  import Effect.Test.Mutate as Native
  #[check_mutations(mutators = [Native.not-a-plugin])]
  subject :: Int -> Int
  subject x = x
  main :: Unit -> Int
  main _ = 0
"#);
    let error = unknown.check().expect_err("normal identifier resolution must reject unknown plugin aliases");
    assert!(error.contains("not-a-plugin"), "{error}");
    let string_law = Fixture::new("typed-string-law", r#"
module StringLaw where
  import Data.List
  import Effect.Test.Mutate
  #[mutator]
  invalid :: MutateCtx -> CoreExpr -> List Mutant
  invalid ctx expression = if ctx-has-law ctx "Commutative" expression then [] else []
  main :: Unit -> Int
  main _ = 0
"#);
    let error = string_law.check().expect_err("law references are typed identifiers, not source strings");
    assert!(error.contains("LawId") || error.contains("type"), "{error}");
}

#[test]
fn a_proved_law_with_a_familiar_name_is_not_an_axiom_for_another_equation() {
    let fake_law = r#"
module Algebra.Commutative where
  import Algebra.Semigroup
  export Commutative, comm-witness
  signature Commutative a where
    comm-witness :: a -> Unit
    law comm :: using (s :: Semigroup a) => (x :: a) -> (y :: a) -> Eq (x <> y) (x <> y)
"#;
    let fixture = Fixture::with_commutative("typed-forged-law-shape", r#"
module ForgedLawTarget where
  import Algebra.Semigroup
  import Algebra.Commutative
  import Data.Finite
  import Data.List
  import Effect.Test.Mutate
  data Side where
    First :: Side
    Second :: Side
  implicit instance Finite_Side :: Finite Side where
    enumerate _ = [First, Second]
  implicit instance Semigroup_Side :: Semigroup Side where
    (<>) a _ = a
  implicit instance Commutative_Side :: Commutative Side where
    comm-witness _ = ()
  #[check_mutations(mutators = [swap-non-comm])]
  combine :: Side -> Side -> Side
  combine a b = a <> b
  main :: Unit -> Int
  main _ = 0
"#, fake_law);
    let result = fixture.mutate(&["--fn", "combine"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    assert_eq!(count(&report(&result), "survived"), 1,
        "proving x <> y == x <> y must not justify swapping a noncommutative projection");
}

#[test]
fn typed_quotation_retains_checked_expression_without_executing_it() {
    let fixture = Fixture::new("typed-quote-not-evaluation", r#"
module QuoteTarget where
  import Data.List
  import Effect.Test.Mutate
  forever :: Unit ->{Diverge} Int
  forever () = forever ()
  quoted :: CoreExpr
  quoted = core-value (forever ())
  main :: Unit -> Int
  main _ = case quoted of CCall _ _ [_] -> 0; COpaque _ _ -> 0; _ -> 1
"#);
    assert_eq!(fixture.run().expect("quotation must neither execute nor inherit its operand's Diverge effect"), 0);
}

#[test]
fn typed_quotation_rejects_nonclosed_operands_and_first_class_intrinsic_use() {
    for (tag, declaration) in [
        ("nonclosed", "quote-local :: Int -> CoreExpr\n  quote-local value = core-value value"),
        ("partial", "quote-function :: Int -> CoreExpr\n  quote-function = core-value"),
    ] {
        let source = format!("module InvalidQuotation where\n  import Effect.Test.Mutate\n  {declaration}\n  main :: Unit -> Int\n  main _ = 0\n");
        let fixture = Fixture::new(&format!("typed-quote-{tag}"), &source);
        let error = fixture.check().expect_err("unsupported quotation must not become a runtime external or fabricated identity");
        assert!(error.contains("core-value") || error.to_lowercase().contains("closed"), "{tag}: {error}");
    }
}

#[test]
fn incomplete_finite_enumeration_is_not_complete_carrier_evidence() {
    let fixture = Fixture::new("typed-incomplete-finite", r#"
module MissingCarrierValue where
  import Algebra.Semigroup
  import Algebra.Commutative
  import Data.Finite
  import Data.List
  import Effect.Test.Mutate
  import Effect.Test.Property
  data Carrier where
    First :: Carrier
    Second :: Carrier
    Missing :: Carrier
  implicit instance Finite_Carrier :: Finite Carrier where
    enumerate _ = [First, Second]
  implicit instance Sample_Carrier :: Sample Carrier where
    sample = gen-element [First, Second]
  implicit instance Semigroup_Carrier :: Semigroup Carrier where
    (<>) a b = case a of
      Missing -> First
      _ -> case b of Missing -> Second; _ -> First
  implicit instance Commutative_Carrier :: Commutative Carrier where
    comm-witness _ = ()
  subject :: Carrier -> Carrier -> Carrier
  subject a b = a <> b
  main :: Unit -> Int
  main _ = 0
"#);
    let result = fixture.mutate(&["--fn", "subject", "--mutators", "swap-non-comm"]);
    assert!(!result.status.success(), "an omitted real constructor cannot certify universal commutativity\n{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "equivalent"), 0);
    assert_eq!(count(&document, "survived"), 1);
}

#[test]
fn installed_seed_uses_real_embedded_default_plugins_outside_the_checkout() {
    let fixture = Fixture { directory: common::project("typed-installed-seed", &[("Main.cinch", r#"
module InstalledConsumer where
  import Data.Bool
  subject :: Bool -> Int
  subject condition = if condition then 1 else 0
  main :: Unit -> Int
  main _ = 0
"#)]) };
    let bin = fixture.directory.join("installed/bin");
    std::fs::create_dir_all(&bin).expect("create isolated toolchain bin");
    let compiler = bin.join("cinch");
    std::fs::copy(env!("CARGO_BIN_EXE_cinch"), &compiler).expect("install the actual freshly built seed binary");
    let empty_stdlib = fixture.directory.join("empty-stdlib");
    std::fs::create_dir(&empty_stdlib).expect("create source-free stdlib root");
    std::fs::write(empty_stdlib.join(".cinchpkg"), r#"{"schema":2,"name":"test/empty","version":"0.0.0","prelude":"none","modules":[],"order":[]}"#)
        .expect("write real empty source-package manifest to disable checkout fallback");
    let result = Command::new(compiler).current_dir(&fixture.directory)
        .env("CINCH_STDLIB", empty_stdlib)
        .args(["mutate", "--verify", "--json", "--fn", "subject"])
        .arg(fixture.directory.join("Main.cinch")).output().expect("run installed actual seed");
    assert!(!result.status.success(), "the real default branch mutant must remain visible\n{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "total"), 3);
    assert_eq!(count(&document, "survived"), 3);
    assert_eq!(count(&document, "killed"), 0);
    assert_eq!(count(&document, "equivalent"), 0);
}

#[test]
fn a_law_helper_requiring_commutativity_is_not_universal_evidence() {
    let fixture = Fixture::new("typed-precondition-not-proof", r#"
module AssumedLaw where
  import Algebra.Semigroup
  import Algebra.Commutative
  import Data.Bool
  import Data.Finite
  import Data.List
  import Relation.Eq
  import Effect.Test.Mutate
  import Effect.Test.Property
  data Side where
    Left :: Side
    Right :: Side
  implicit instance Eq_Side :: Eq Side where
    (==) a b = case (a, b) of
      (Left, Left) -> True
      (Right, Right) -> True
      _ -> False
    (/=) a b = case (a, b) of
      (Left, Left) -> False
      (Right, Right) -> False
      _ -> True
  implicit instance Finite_Side :: Finite Side where
    enumerate _ = [Left, Right]
  implicit instance Sample_Side :: Sample Side where
    sample = gen-pure Left
  left-op :: Side -> Side -> Side
  left-op a _ = a
  precondition-only :: using (Eq (left-op x y) (left-op y x)) => (x :: Side) -> (y :: Side) -> Unit
  precondition-only _ _ = ()
  implicit instance Semigroup_Side :: Semigroup Side where
    (<>) a b = left-op a b
  implicit instance Commutative_Side :: Commutative Side where
    comm-witness _ = let { witness :: Eq (left-op Left Left) (left-op Left Left); witness = refl } in
      case Yes witness of
        Yes fact -> precondition-only Left Left
        No _ -> ()
  subject :: Side -> Side -> Side
  subject a b = a <> b
  main :: Unit -> Int
  main _ = 0
"#);
    let result = fixture.mutate(&["--fn", "subject", "--mutators", "swap-non-comm"]);
    assert!(!result.status.success(), "assuming commutativity at a helper call cannot prove this noncommutative operator\n{}", output_text(&result));
    let document = report(&result);
    assert_eq!(count(&document, "equivalent"), 0);
    assert_eq!(count(&document, "survived"), 1);
}

#[test]
fn reflection_authority_is_not_a_foreign_marker_or_public_symbol_constructor() {
    for (tag, declaration) in [
        ("foreign-marker", "foreign import ccall \"cinch.compiler.core-value\" quote :: forall a. a -> CoreExpr\n  forged :: CoreExpr\n  forged = quote (0 :: Int)"),
        ("private-symbol", "forged :: CoreSymbol\n  forged = MkCoreSymbol \"Data.Machine.wrapping-add-u8\""),
    ] {
        let source = format!("module UntrustedReflection where\n  import Effect.Test.Mutate\n  {declaration}\n  main :: Unit -> Int\n  main _ = 0\n");
        let fixture = Fixture::new(&format!("typed-authority-{tag}"), &source);
        let error = fixture.check().expect_err("defining authority must come from the checked canonical module, never marker strings or inaccessible constructors");
        assert!(error.contains("quote") || error.contains("foreign") || error.contains("intrinsic") || error.contains("MkCoreSymbol"), "{tag}: {error}");
    }
}

#[test]
fn native_generated_unbounded_law_counterexample_fails_baseline_not_as_a_kill() {
    let fixture = Fixture::new("typed-generated-law-counterexample", r#"
module GeneratedLawFailure where
  import Algebra.Semigroup
  import Algebra.Commutative
  import Data.Int
  import Effect.Test.Property
  import Effect.Test.Mutate
  data Infinite where
    Wrap :: Int -> Infinite
  implicit instance Sample_Infinite :: Sample Infinite where
    sample = gen-map Wrap (gen-int 100)
  implicit instance Semigroup_Infinite :: Semigroup Infinite where
    (<>) a _ = a
  implicit instance Commutative_Infinite :: Commutative Infinite where
    comm-witness _ = ()
  #[check_mutations(mutators = [swap-non-comm])]
  subject :: Infinite -> Infinite -> Infinite
  subject a b = a <> b
  main :: Unit -> Int
  main _ = 0
"#);
    let error = fixture.check().expect_err("the real native Sample/prop-check path must find the false unbounded law");
    assert!(error.contains("native generated counterexample"), "must report the actual generated law failure, not pretend samples proved it or skip native evaluation: {error}");
    let result = fixture.mutate(&["--fn", "subject"]);
    assert!(!result.status.success(), "{}", output_text(&result));
    let text = output_text(&result);
    assert!(text.contains("native generated counterexample"), "{text}");
    if let Ok(document) = serde_json::from_slice::<Value>(&result.stdout) {
        assert_eq!(document["killed"].as_u64().unwrap_or(0), 0, "an already false baseline law is never a killed mutant");
        assert_eq!(document["equivalent"].as_u64().unwrap_or(0), 0);
    }
}

#[test]
fn native_default_plugins_do_not_return_illtyped_heterogeneous_call_candidates() {
    let fixture = Fixture::new("typed-default-argument-types", r#"
module HeterogeneousDefault where
  import Data.Bool
  keep :: Int -> Bool -> Int
  keep value condition = if condition then value else 0
  subject :: Int -> Bool -> Int
  subject value condition = keep value condition
  main :: Unit -> Int
  main _ = 0
"#);
    let result = fixture.mutate(&["--fn", "subject"]);
    let document = report(&result);
    assert!(count(&document, "total") > 0, "the valid duplicate-application candidate must still be generated");
    assert_eq!(count(&document, "killed"), 0, "returning an illtyped candidate is not a kill");
    assert_eq!(count(&document, "timed_out"), 0);
    assert_eq!(count(&document, "total"), count(&document, "survived") + count(&document, "equivalent"), "the native default set must not emit an invalid Int/Bool operand swap");
}
