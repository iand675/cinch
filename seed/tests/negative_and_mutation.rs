//! End-to-end tests for:
//!   1. Compile-time negative testing (`#[compile_fail(...)]`)
//!   2. Automatic vacuity checking (`by bv_decide` hypotheses & `machine` contracts)
//!   3. Rebranded `Effect.Test.Property` (`Sample`, `MutateValue`, algebraic laws)
//!   4. Compiler-driven Core/AST mutation testing (`#[check_mutations]`,
//!      `#[skip_mutations]`, language-level `#[mutator]` plugins, `bv_decide`
//!      equivalent-mutant filtering, and `cinch mutate --verify` / `--tests`).
//!
//! Routed through `common::source_frontend` so every test runs identically on
//! both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use common::source_frontend::{check_sources as check_source, run_source};
use std::process::Command;

const DATA_FINITE: &str = include_str!("../prelude/Data/Finite.cinch");
const ALGEBRA_COMMUTATIVE: &str = include_str!("../prelude/Algebra/Commutative.cinch");
const EFFECT_TEST_PROPERTY: &str = include_str!("../prelude/Effect/Test/Property.cinch");
const EFFECT_TEST_MUTATE: &str = include_str!("../prelude/Effect/Test/Mutate.cinch");

fn check_with_testing_stdlib(tag: &str, main_src: &str) -> Result<(), String> {
    let dir = common::project(
        tag,
        &[
            ("Data.Finite.cinch", DATA_FINITE),
            ("Algebra.Commutative.cinch", ALGEBRA_COMMUTATIVE),
            ("Effect.Test.Property.cinch", EFFECT_TEST_PROPERTY),
            ("Effect.Test.Mutate.cinch", EFFECT_TEST_MUTATE),
            ("Main.cinch", main_src),
        ],
    );
    common::drive_with_profile(
        cinch::driver::Mode::Check,
        cinch::check::StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &cinch::core::TargetProfile::native(),
    )
    .map(|_| ())
}

fn run_with_testing_stdlib(tag: &str, main_src: &str) -> Result<i32, String> {
    let dir = common::project(
        tag,
        &[
            ("Data.Finite.cinch", DATA_FINITE),
            ("Algebra.Commutative.cinch", ALGEBRA_COMMUTATIVE),
            ("Effect.Test.Property.cinch", EFFECT_TEST_PROPERTY),
            ("Effect.Test.Mutate.cinch", EFFECT_TEST_MUTATE),
            ("Main.cinch", main_src),
        ],
    );
    common::drive_with_profile(
        cinch::driver::Mode::Run,
        cinch::check::StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &cinch::core::TargetProfile::native(),
    )
}

#[test]
fn compile_fail_accepts_expected_errors_across_categories_and_erases_from_codegen() {
    let src = r#"
module CompileFailDemo where

  import Data.Bool
  import Data.Machine
  import Data.Nat
  import Data.Option

  export good-add, main

  good-add :: U8 -> U8 -> U8
  good-add a b = wrapping-add-u8 a b

  -- 1. Type error category
  #[compile_fail(type)]
  bad-type :: Int -> Bool
  bad-type x = x

  -- 2. Refinement obligation category
  #[compile_fail(refinement)]
  bad-ref :: Nat -> refined (r > 0) Nat
  bad-ref _ = 0

  -- 3. Proof category with message substring
  #[compile_fail(proof, "disproved")]
  proof bad-bv-proof :: (x :: U8) -> Eq (wrapping-add-u8 x 1) x
  proof bad-bv-proof x = by bv_decide

  -- 4. Bare message shorthand
  #[compile_fail("disproved")]
  proof bad-bv-short :: (x :: U8) -> Eq (eq-u8 x 0) True
  proof bad-bv-short x = by bv_decide

  -- 5. Bare compile_fail
  #[compile_fail]
  bad-bare :: U8 -> U8
  bad-bare x = True

  -- 6. Model checking category (violated machine contract)
  step-inc :: Nat -> Option Nat
  step-inc n = if n < 3 then Some (n + 1) else None

  machine TinyCounter where {
    state = Nat;
    init = 0;
    actions = [step-inc];
    max_states = 16;
  }

  #[compile_fail(model)]
  contract safety broken-bound for TinyCounter where {
    always = (\s -> s < 2);
  }

  main :: Unit -> Int
  main _ = if eq-u8 (good-add 20 22) 42 then 0 else 1
"#;

    let code = run_source(src).expect("module with valid #[compile_fail] cases must compile & run");
    assert_eq!(code, 0, "valid runtime code must still execute cleanly");
}

#[test]
fn compile_fail_rejects_unexpected_success_wrong_category_and_invalid_category() {
    // 1. Unexpected success must fail compilation!
    let unexpectedly_ok = r#"
module CfUnexpectedOk where
  import Data.Machine

  #[compile_fail(type)]
  actually-valid :: U8 -> U8
  actually-valid x = x

  main :: Unit -> Int
  main _ = 0
"#;
    let err = check_source(unexpectedly_ok, "CfUnexpectedOk")
        .expect_err("expected #[compile_fail] on valid fn to fail");
    assert!(
        err.contains("unexpectedly compiled"),
        "expected unexpected-success diagnostic, got: {err}"
    );

    // 2. Wrong category must fail compilation!
    let wrong_cat = r#"
module CfWrongCat where
  #[compile_fail(model)]
  actually-type-error :: Int -> Bool
  actually-type-error x = x

  main :: Unit -> Int
  main _ = 0
"#;
    let err2 = check_source(wrong_cat, "CfWrongCat")
        .expect_err("expected wrong #[compile_fail] category to fail");
    assert!(
        err2.contains("failed in category `type` instead of `model`"),
        "expected category mismatch diagnostic, got: {err2}"
    );

    // 3. Unknown category must be rejected cleanly with valid category list!
    let bad_cat = r#"
module CfBadCat where
  #[compile_fail(rung)]
  foo :: Int -> Bool
  foo x = x

  main :: Unit -> Int
  main _ = 0
"#;
    let err3 = check_source(bad_cat, "CfBadCat")
        .expect_err("expected unknown category `rung` to be rejected");
    assert!(
        err3.contains("unknown `#[compile_fail]` category `rung`"),
        "expected unknown-category diagnostic, got: {err3}"
    );
}

#[test]
fn vacuity_checks_catch_unsatisfiable_bv_decide_and_unreachable_machine_contracts() {
    // 1. Contradictory hypotheses in `by bv_decide` -> rejected as vacuous!
    let vacuous_bv = r#"
module VacuousBv where
  import Data.Bool
  import Data.Machine

  proof contradictory-hyps ::
    (x :: U8) ->
    (h1 :: Eq x 1) ->
    (h2 :: Eq x 2) ->
    Eq x 99
  proof contradictory-hyps x h1 h2 = by bv_decide

  main :: Unit -> Int
  main _ = 0
"#;
    let err = check_source(vacuous_bv, "VacuousBv")
        .expect_err("expected contradictory bv_decide hypotheses to be rejected as vacuous");
    assert!(
        err.contains("vacuous proof hypothesis"),
        "expected vacuous hypothesis error, got: {err}"
    );

    // 2. Satisfiable hypothesis + inline #[compile_fail(proof, "vacuous")] self-test -> succeeds!
    let valid_and_negative_vac = r#"
module NonVacuousBv where
  import Data.Bool
  import Data.Machine

  proof non-vacuous-ok :: (x :: U8) -> (h :: Eq x 1) -> Eq (wrapping-add-u8 x 1) 2
  proof non-vacuous-ok x h = by bv_decide

  #[compile_fail(proof, "vacuous")]
  proof caught-vacuous :: (x :: U8) -> (h1 :: Eq x 1) -> (h2 :: Eq x 2) -> Eq x 42
  proof caught-vacuous x h1 h2 = by bv_decide

  main :: Unit -> Int
  main _ = 0
"#;
    check_source(valid_and_negative_vac, "NonVacuousBv")
        .expect("non-vacuous proof and #[compile_fail(proof, \"vacuous\")] must pass");

    // 3. Machine contract with unreachable `assume` and unreachable `leads_to` antecedent!
    let vacuous_machine = r#"
module VacuousMachine where
  import Data.Bool
  import Data.Nat
  import Data.Option

  step :: Nat -> Option Nat
  step n = if n < 2 then Some (n + 1) else Some 0

  machine SmallLoop where {
    state = Nat;
    init = 0;
    actions = [step];
    max_states = 16;
  }

  #[compile_fail(model, "vacuous")]
  contract safety unreachable-assume for SmallLoop where {
    assume = (\s -> s == 99);
    always = (\s -> s == 0);
  }

  #[compile_fail(model, "vacuous")]
  contract liveness unreachable-leads-to for SmallLoop where {
    leads_to = (\s -> s == 99) ~> (\s -> s == 0);
  }

  contract safety valid-bound for SmallLoop where {
    always = (\s -> s <= 2);
  }

  contract liveness valid-reset for SmallLoop where {
    leads_to = (\s -> s == 2) ~> (\s -> s == 0);
  }

  main :: Unit -> Int
  main _ = 0
"#;
    check_source(vacuous_machine, "VacuousMachine")
        .expect("vacuous machine contracts should be caught by #[compile_fail(model, \"vacuous\")] while valid ones pass");
}

#[test]
fn property_sample_mutate_value_and_algebraic_laws_work_end_to_end() {
    let src = r#"
module PropertyLawsDemo where

  import Algebra.Commutative
  import Algebra.Semigroup
  import Data.Bool
  import Data.Finite
  import Data.List
  import Data.Machine hiding (Finite)
  import Data.Nat
  import Data.Option
  import Data.Result
  import Effect.Test.Property
  import Relation.Eq

  -- User-defined finite ADT: 2-element non-commutative tag pair
  data PairTag where
    MkPairTag :: U8 -> U8 -> PairTag

  pair-tag-eq :: PairTag -> PairTag -> Bool
  pair-tag-eq a b = case (a, b) of
    (MkPairTag a1 a2, MkPairTag b1 b2) -> eq-u8 a1 b1 && eq-u8 a2 b2

  implicit instance Eq_PairTag :: Eq PairTag where
    (==) = pair-tag-eq
    (/=) a b = not (pair-tag-eq a b)

  implicit instance Sample_PairTag :: Sample PairTag where
    sample = gen-map (\p -> case p of (x, y) -> MkPairTag x y) (gen-pair gen-u8 gen-u8)

  -- Non-commutative but associative semigroup operation: keep left's first, right's second
  combine-non-comm :: PairTag -> PairTag -> PairTag
  combine-non-comm a b = case (a, b) of
    (MkPairTag a1 _, MkPairTag _ b2) -> MkPairTag a1 b2

  -- Commutative & associative operation: bitwise OR componentwise (also idempotent!)
  combine-comm-idem :: PairTag -> PairTag -> PairTag
  combine-comm-idem a b = case (a, b) of
    (MkPairTag a1 a2, MkPairTag b1 b2) -> MkPairTag (bit-or-u8 a1 b1) (bit-or-u8 a2 b2)

  implicit instance Semigroup_PairTag :: Semigroup PairTag where
    (<>) = combine-comm-idem

  implicit instance Commutative_PairTag :: Commutative PairTag where
    comm-witness _ = ()

  implicit instance Idempotent_PairTag :: Idempotent PairTag where
    idempotent-witness _ = ()

  main :: Unit -> Int
  main _ =
    -- 1. Commutative & associative & idempotent op passes all three law checks
    let ok1 = case prop-check-assoc combine-comm-idem of Ok _ -> True; Err _ -> False in
    let ok2 = case prop-check-comm combine-comm-idem of Ok _ -> True; Err _ -> False in
    let ok3 = case prop-check-idempotent combine-comm-idem of Ok _ -> True; Err _ -> False in
    -- 2. Non-commutative op passes assoc & idempotent, FAILS commutativity with shrunk counterexample!
    let ok4 = case prop-check-assoc combine-non-comm of Ok _ -> True; Err _ -> False in
    let ok5 = case prop-check-comm combine-non-comm of Err failure -> prop-failure-shrinks failure > 0 && (case prop-failure-shrunk failure of (a, b) -> not (pair-tag-eq (combine-non-comm a b) (combine-non-comm b a))); Ok _ -> False in
    -- 3. MutateValue perturbations on U8 & Bool
    let ok6 = case perturb (0 :: U8) of Cons _ _ -> True; Nil -> False in
    let ok7 = case prop-check-perturbed (\b -> not (not b) == b) of Ok _ -> True; Err _ -> False in
    -- 4. Round-trip property check
    let ok8 = case prop-check-roundtrip (\x -> wrapping-add-u8 x 1) (\y -> Some (wrapping-sub-u8 y 1)) of Ok _ -> True; Err _ -> False in
    if ok1 && ok2 && ok3 && ok4 && ok5 && ok6 && ok7 && ok8 then 0 else 1
"#;

    let code = run_with_testing_stdlib("prop-laws-demo", src)
        .expect("Effect.Test.Property laws & MutateValue test must compile & run");
    assert_eq!(code, 0, "all Effect.Test.Property algebraic law checks must pass");
}

#[test]
fn check_mutations_and_language_level_mutator_plugins_verify_and_catch_gaps() {
    // 1. Tightly proved function with `#[check_mutations]` passes (all mutants killed)!
    let tight_kernel = r#"
module TightKernel where
  import Data.Bool
  import Data.Machine
  import Effect.Test.Mutate (flip-comparison, flip-boolean-branch)

  #[check_mutations(mutators = [flip-comparison, flip-boolean-branch])]
  is-valid-code :: U8 -> U8
  is-valid-code x = if eq-u8 x 1 then 1 else 0

  #[skip_mutations]
  untested-debug-helper :: U8 -> U8
  untested-debug-helper x = x

  proof spec-one :: Eq (is-valid-code 1) 1
  proof spec-one = by bv_decide

  proof spec-not-one :: (x :: U8) -> (h :: Eq (ne-u8 x 1) True) -> Eq (is-valid-code x) 0
  proof spec-not-one x h = by bv_decide

  main :: Unit -> Int
  main _ = if eq-u8 (is-valid-code 1) 1 then 0 else 1
"#;
    let code = run_source(tight_kernel)
        .expect("tightly verified #[check_mutations] function must compile & run");
    assert_eq!(code, 0);

    // 2. Weakly proved function with `#[check_mutations]` FAILS compilation with surviving mutant!
    let weak_kernel = r#"
module WeakKernel where
  import Data.Bool
  import Data.Machine
  import Effect.Test.Mutate (flip-boolean-branch)

  #[check_mutations(mutators = [flip-boolean-branch])]
  is-valid-code :: U8 -> U8
  is-valid-code x = if eq-u8 x 1 then 1 else 0

  -- Only tests x == 1, NEVER tests x /= 1 -> `force if-branch true` mutant survives!
  proof only-one :: Eq (is-valid-code 1) 1
  proof only-one = by bv_decide

  main :: Unit -> Int
  main _ = 0
"#;
    let err = check_source(weak_kernel, "WeakKernel")
        .expect_err("expected weak proof to fail #[check_mutations] with surviving mutant");
    assert!(
        err.contains("surviving non-equivalent mutant"),
        "expected surviving mutant diagnostic, got: {err}"
    );

    // 3. String literal in `mutators = [...]` must be rejected (identifiers only)!
    let string_mutator = r#"
module StringMutatorRejected where
  import Data.Machine

  #[check_mutations(mutators = ["flip-comparison"])]
  f :: U8 -> U8
  f x = x

  main :: Unit -> Int
  main _ = 0
"#;
    let err_str = check_source(string_mutator, "StringMutatorRejected")
        .expect_err("expected string literal in mutators = [...] to be rejected");
    assert!(
        err_str.contains("language-level identifiers, not string literal"),
        "expected identifier-only error, got: {err_str}"
    );

    // 4. Custom user-defined pure-Cinch `#[mutator]` plugin referenced by language-level identifier!
    let custom_plugin = r#"
module CustomMutatorPlugin where
  import Data.Bool
  import Data.List
  import Data.Machine
  import Data.String
  import Effect.Test.Mutate

  -- Domain-specific pure-Cinch mutator plugin: replaces any `wrapping-add-u8 a b` with `a` (drops increment!)
  #[mutator]
  drop-u8-increment :: MutateCtx -> CoreExpr -> List Mutant
  drop-u8-increment _ expr = case expr of
    CCall _ (CGlobal _ operator) [a, _] -> case core-value wrapping-add-u8 of
      CGlobal _ expected -> if symbol-equal operator expected then [mutant "drop u8 increment" a] else Nil
      _ -> Nil
    _ -> Nil

  #[check_mutations(mutators = [drop-u8-increment])]
  bump-epoch :: U8 -> U8
  bump-epoch e = wrapping-add-u8 e 1

  -- Proof catches the custom `drop-u8-increment` mutant!
  proof bump-changes :: (e :: U8) -> Eq (ne-u8 (bump-epoch e) e) True
  proof bump-changes e = by bv_decide

  main :: Unit -> Int
  main _ = if eq-u8 (bump-epoch 5) 6 then 0 else 1
"#;
    let code2 = run_with_testing_stdlib("custom-mutator-ok", custom_plugin)
        .expect("custom pure-Cinch #[mutator] plugin must execute and pass when killed by proof");
    assert_eq!(code2, 0);

    // 5. Same custom `#[mutator]` plugin FAILS when the proof does NOT catch the dropped increment!
    let custom_plugin_uncaught = r#"
module CustomMutatorUncaught where
  import Data.Bool
  import Data.List
  import Data.Machine
  import Data.String
  import Effect.Test.Mutate

  #[mutator]
  drop-u8-increment :: MutateCtx -> CoreExpr -> List Mutant
  drop-u8-increment _ expr = case expr of
    CCall _ (CGlobal _ operator) [a, _] -> case core-value wrapping-add-u8 of
      CGlobal _ expected -> if symbol-equal operator expected then [mutant "drop u8 increment" a] else Nil
      _ -> Nil
    _ -> Nil

  #[check_mutations(mutators = [drop-u8-increment])]
  bump-epoch :: U8 -> U8
  bump-epoch e = wrapping-add-u8 e 1

  main :: Unit -> Int
  main _ = 0
"#;
    let err_custom = check_with_testing_stdlib("custom-mutator-uncaught", custom_plugin_uncaught)
        .expect_err("expected custom #[mutator] plugin mutant to survive and fail #[check_mutations]");
    assert!(
        err_custom.contains("[drop-u8-increment] drop u8 increment"),
        "expected custom mutator plugin label in diagnostic, got: {err_custom}"
    );
}

#[test]
fn cinch_mutate_cli_verify_and_tests_schemata_work_end_to_end() {
    // The staged harness selects its adapter; otherwise exercise the seed CLI.
    let bin = std::env::var_os("CINCH_TEST_COMPILER")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_BIN_EXE_cinch")));
    let tmp = std::env::temp_dir().join(format!("cinch_mutate_cli_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);

    // 1. `cinch mutate --verify --json`
    let verify_file = tmp.join("VerifyTarget.cinch");
    std::fs::write(
        &verify_file,
        r#"
module VerifyTarget where
  import Data.Bool
  import Data.Machine
  import Effect.Test.Mutate (flip-comparison, flip-boolean-branch)

  #[check_mutations(mutators = [flip-comparison, flip-boolean-branch])]
  gate :: U8 -> U8
  gate x = if eq-u8 x 1 then 1 else 0

  proof gate-one :: Eq (gate 1) 1
  proof gate-one = by bv_decide

  proof gate-other :: (x :: U8) -> (h :: Eq (ne-u8 x 1) True) -> Eq (gate x) 0
  proof gate-other x h = by bv_decide

  main :: Unit -> Int
  main _ = 0
"#,
    )
    .unwrap();

    let out = Command::new(&bin)
        .args(["mutate", "--verify", "--json", verify_file.to_str().unwrap()])
        .output()
        .expect("invoke cinch mutate --verify");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "cinch mutate --verify failed: stdout={stdout} stderr={stderr}"
    );
    assert!(
        stdout.contains("\"survived\":0") && !stdout.contains("\"killed\":0"),
        "expected killed > 0 and survived == 0 in JSON report, got: {stdout}"
    );

    // 2. `cinch mutate --tests --json` (single-binary mutant schemata!)
    let tests_file = tmp.join("RuntimeSchemataTarget.cinch");
    std::fs::write(
        &tests_file,
        r#"
module RuntimeSchemataTarget where
  import Data.Bool
  import Data.Machine
  import Effect.Test.Mutate (flip-comparison, flip-boolean-branch)

  clamp-flag :: U8 -> U8
  clamp-flag x = if eq-u8 x 1 then 1 else 0

  main :: Unit -> Int
  main _ =
    if eq-u8 (clamp-flag 1) 1 && eq-u8 (clamp-flag 0) 0 && eq-u8 (clamp-flag 2) 0 then 0
    else 1
"#,
    )
    .unwrap();

    let out2 = Command::new(&bin)
        .args([
            "mutate",
            "--tests",
            "--fn",
            "clamp-flag",
            "--mutators",
            "flip-comparison,flip-boolean-branch",
            "--json",
            tests_file.to_str().unwrap(),
        ])
        .output()
        .expect("invoke cinch mutate --tests");
    let stdout2 = String::from_utf8_lossy(&out2.stdout);
    let stderr2 = String::from_utf8_lossy(&out2.stderr);
    assert!(
        out2.status.success(),
        "cinch mutate --tests failed: stdout={stdout2} stderr={stderr2}"
    );
    assert!(
        stdout2.contains("\"survived\":0") && !stdout2.contains("\"killed\":0"),
        "expected runtime mutant schemata to kill all mutants, got: {stdout2}"
    );

    // Imported, aliased identifiers execute the same checked plugin in the CLI.
    let plugin_file = tmp.join("PluginTarget.cinch");
    std::fs::write(&plugin_file, format!("{DATA_FINITE}\n{ALGEBRA_COMMUTATIVE}\n{EFFECT_TEST_PROPERTY}\n{EFFECT_TEST_MUTATE}\n{}", r#"
module DomainPlugins where
  import Data.Bool
  import Data.Finite
  import Data.List
  import Data.Option
  import Data.Result
  import Data.String
  import Effect.Test.Mutate
  import Effect.Test.Property
  import Relation.Eq
  export Colour, Red, Blue, flip-colour, colour-law
  data Colour where
    Red :: Colour
    Blue :: Colour
  implicit instance Eq_Colour :: Eq Colour where
    (==) a b = case (a, b) of (Red, Red) -> True; (Blue, Blue) -> True; _ -> False
    (/=) a b = not (a == b)
  implicit instance Finite_Colour :: Finite Colour where
    enumerate _ = [Red, Blue]
  implicit instance Sample_Colour :: Sample Colour where
    sample = gen-finite
  implicit instance MutateValue_Colour :: MutateValue Colour where
    perturb = perturb-finite
  decode-colour :: CoreExpr -> Option Colour
  decode-colour expr = case (expr, core-value Red, core-value Blue) of
    (CGlobal _ actual, CGlobal _ red, CGlobal _ blue) ->
      if symbol-equal actual red then Some Red else if symbol-equal actual blue then Some Blue else None
    _ -> None
  encode-colour :: Colour -> CoreExpr
  encode-colour colour = case colour of Red -> core-value Red; Blue -> core-value Blue
  #[mutator]
  flip-colour :: MutateCtx -> CoreExpr -> List Mutant
  flip-colour = mutate-values decode-colour encode-colour
  colour-reflexive :: Colour -> Bool
  colour-reflexive colour = colour == colour
  colour-law :: Unit -> Bool
  colour-law _ = case prop-check-perturbed colour-reflexive of Ok _ -> True; Err _ -> False
module PluginTarget where
  import Data.Bool
  import DomainPlugins (Colour, Red, Blue)
  import DomainPlugins as Domain
  #[check_mutations(mutators = [Domain.flip-colour])]
  default-colour :: Unit -> Colour
  default-colour _ = Red
  main :: Unit -> Int
  main _ = if Domain.colour-law () then (case default-colour () of Red -> 0; Blue -> 1) else 2
"#)).unwrap();
    let plugin = Command::new(&bin)
        .args(["mutate", "--verify", "--json", plugin_file.to_str().unwrap()])
        .output().expect("invoke imported mutator plugin");
    let plugin_stdout = String::from_utf8_lossy(&plugin.stdout);
    let plugin_stderr = String::from_utf8_lossy(&plugin.stderr);
    assert!(!plugin.status.success() && plugin_stdout.contains("\"survived\":1"),
        "uncaught imported plugin must produce one surviving mutant: {plugin_stdout} {plugin_stderr}");
    let plugin_runtime = Command::new(&bin)
        .args(["mutate", "--tests", "--fn", "default-colour", "--json", plugin_file.to_str().unwrap()])
        .output().expect("execute domain value mutation");
    let plugin_runtime_stdout = String::from_utf8_lossy(&plugin_runtime.stdout);
    let plugin_runtime_stderr = String::from_utf8_lossy(&plugin_runtime.stderr);
    assert!(plugin_runtime.status.success() && plugin_runtime_stdout.contains("\"killed\":1"),
        "Finite/Sample/MutateValue ADT plugin must execute and be caught: {plugin_runtime_stdout} {plugin_runtime_stderr}");

    // A branch mutant that loops must be bounded and never reported as killed.
    let timeout_file = tmp.join("TimeoutTarget.cinch");
    std::fs::write(&timeout_file, r#"
module TimeoutTarget where
  import Data.Bool
  import Data.Machine
  import Effect.Test.Mutate (flip-boolean-branch)
  countdown :: U8 ->{Diverge} U8
  countdown n = if eq-u8 n 0 then 0 else countdown (wrapping-sub-u8 n 1)
  main :: Unit ->{Diverge} Int
  main _ = if eq-u8 (countdown 3) 0 then 0 else 1
"#).unwrap();
    let timeout = Command::new(&bin)
        .env("CINCH_MUTANT_TIMEOUT_SECONDS", "1")
        .args(["mutate", "--tests", "--fn", "countdown", "--mutators",
            "flip-boolean-branch", "--json", timeout_file.to_str().unwrap()])
        .output().expect("invoke bounded runtime mutation");
    let timeout_stdout = String::from_utf8_lossy(&timeout.stdout);
    let timeout_stderr = String::from_utf8_lossy(&timeout.stderr);
    assert!(!timeout.status.success() && timeout_stdout.contains("\"timed_out\":1"),
        "looping mutant must time out without becoming a killed mutant: {timeout_stdout} {timeout_stderr}");
    let _ = std::fs::remove_dir_all(&tmp);
}
