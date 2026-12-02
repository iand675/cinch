mod common;

use cinch::driver::Mode;

const SOURCE: &str = r#"
module Main where
  import Data.Machine
  import Data.Nat
  import Data.Wide

  mix :: U128 -> U128
  mix value = bit-xor-u128 value (wrapping-shl-u128 value 1)

  circuit :: U128 -> U128
  circuit value =
    let a = mix value in
    let b = mix a in
    let c = mix b in
    let d = mix c in
    let e = mix d in
    let f = mix e in
    let g = mix f in
    let h = mix g in
    let i = mix h in
    let j = mix i in
    let k = mix j in
    mix k

  alias :: U128 -> U128
  alias value = circuit value

  proof alias-definition :: (value :: U128) -> Eq (alias value) (circuit value)
  alias-definition value = by refl

  proof alias-bitvectors :: (value :: U128) -> Eq (alias value) (circuit value)
  alias-bitvectors value = by bv_decide

  proof alias-rewrite :: (value :: U128) -> Eq (alias value) (circuit value)
  alias-rewrite value = by simp [alias-definition]

  proof concrete-machine :: Eq (mix 3) 5
  concrete-machine = by refl

  apply-word :: (U128 -> U128) -> U128 -> U128
  apply-word callback value = callback value

  proof concrete-closure :: Eq (apply-word (\value -> value) 3) 3
  concrete-closure = by refl

  nat-identity :: Nat -> Nat
  nat-identity value = value + 0

  proof symbolic-nat :: (value :: Nat) -> Eq (nat-identity value) value
  symbolic-nat value = by refl

  main :: Int
  main = 0
"#;

#[test]
fn symbolic_machine_headers_use_checked_bodies_and_reject_false_definition() {
    let positive = common::project("machine-proof-header", &[("Main.cinch", SOURCE)]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual shared circuit and its proof consumers: {result:?}");

    let mutant = SOURCE.replace(
        "alias value = circuit value",
        "alias value = bit-xor-u128 (circuit value) 1",
    );
    let negative = common::project("machine-proof-header-mutant", &[("Main.cinch", &mutant)]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("a false source definition must not acquire proof authority");
    assert!(error.contains("Disproved"), "the actual shared-circuit body must be refuted: {error}");
    eprintln!("false-definition rejection: {error}");
}

const BOOLEAN_EVIDENCE_SOURCE: &str = r#"
module Main where
  import Data.Machine

  select :: U8 -> U8
  select value = if ne-u8 value 0 then 1 else 0

  proof select-nonzero :: (value :: U8) -> (h :: Eq (ne-u8 value 0) True) -> Eq (select value) 1
  select-nonzero value h = by bv_decide

  proof select-zero :: (value :: U8) -> (h :: Eq (ne-u8 value 0) False) -> Eq (select value) 0
  select-zero value h = by bv_decide

  main :: Int
  main = 0
"#;

#[test]
fn boolean_evidence_uses_actual_checked_literals_and_rejects_false_body() {
    let positive = common::project("machine-proof-bool-evidence", &[("Main.cinch", BOOLEAN_EVIDENCE_SOURCE)]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual True/False evidence: {result:?}");

    let mutant = BOOLEAN_EVIDENCE_SOURCE.replace(
        "if ne-u8 value 0 then 1 else 0",
        "if ne-u8 value 0 then 0 else 1",
    );
    let negative = common::project("machine-proof-bool-evidence-mutant", &[("Main.cinch", &mutant)]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("Boolean evidence must not authorize a false source body");
    assert!(error.contains("Disproved"), "the actual body must be refuted, not merely unsupported: {error}");
    eprintln!("Boolean-evidence false-body rejection: {error}");
}

const NAMED_SCALAR_SOURCE: &str = r#"
module Main where
  import Data.Machine

  expected :: U8
  expected = 1

  zero :: U8
  zero = 0

  select :: U8 -> U8
  select value = if ne-u8 value 0 then expected else zero

  proof select-nonzero :: (value :: U8) -> (h :: Eq (ne-u8 value 0) True) -> Eq (select value) expected
  select-nonzero value h = by bv_decide

  proof select-zero :: (value :: U8) -> (h :: Eq (ne-u8 value 0) False) -> Eq (select value) zero
  select-zero value h = by bv_decide

  main :: Int
  main = 0
"#;

#[test]
fn named_scalar_values_force_actual_checked_nullary_bodies() {
    let positive = common::project("machine-proof-named-scalars", &[("Main.cinch", NAMED_SCALAR_SOURCE)]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual checked zero-argument scalar values: {result:?}");

    let mutant = NAMED_SCALAR_SOURCE.replace(
        "then expected else zero",
        "then zero else expected",
    );
    let negative = common::project("machine-proof-named-scalars-mutant", &[("Main.cinch", &mutant)]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("named scalar values must not authorize a false source body");
    assert!(error.contains("Disproved"), "the actual body must be refuted, not merely unsupported: {error}");
    eprintln!("Named-scalar false-body rejection: {error}");
}

const SELECTED_LLVM_PRIMITIVE_SOURCE: &str = r#"
module Fixture.Prims where
  import Data.Machine

  prim shifted :: U32 -> U32 where
    llvm {
      %r = lshr i32 %0, 8
      ret i32 %r
    } justify verify
"#;

const SELECTED_LLVM_SOURCE: &str = r#"
module Main where
  import Data.Machine
  import Fixture.Prims

  checked-shift :: U32 -> U32
  checked-shift value = shifted value

  reference-shift :: U32 -> U32
  reference-shift value = wrapping-shr-u32 value 8

  proof selected-shift-agrees :: (value :: U32) -> Eq (checked-shift value) (reference-shift value)
  selected-shift-agrees value = by bv_decide

  main :: Int
  main = 0
"#;

#[test]
fn selected_scalar_llvm_uses_actual_payload_and_rejects_mutated_body() {
    let positive = common::project("machine-proof-selected-llvm", &[
        ("Fixture.Prims.cinch", SELECTED_LLVM_PRIMITIVE_SOURCE),
        ("Main.cinch", SELECTED_LLVM_SOURCE),
    ]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual selected scalar LLVM: {result:?}");

    let mutant = SELECTED_LLVM_PRIMITIVE_SOURCE.replace("lshr i32 %0, 8", "shl i32 %0, 8");
    let negative = common::project("machine-proof-selected-llvm-mutant", &[
        ("Fixture.Prims.cinch", &mutant),
        ("Main.cinch", SELECTED_LLVM_SOURCE),
    ]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("an actual wrong selected LLVM body must not acquire proof authority");
    assert!(error.contains("Disproved"), "the actual payload must be refuted, not merely unsupported: {error}");
    eprintln!("Selected-LLVM false-body rejection: {error}");

    let wide_primitive = SELECTED_LLVM_PRIMITIVE_SOURCE.replace("U32", "U64");
    let wide_client = SELECTED_LLVM_SOURCE.replace("U32", "U64")
        .replace("wrapping-shr-u32", "wrapping-shr-u64");
    let abi_mismatch = common::project("machine-proof-selected-llvm-abi", &[
        ("Fixture.Prims.cinch", &wide_primitive),
        ("Main.cinch", &wide_client),
    ]);
    let result = common::drive(Mode::Check, &abi_mismatch, "Main.cinch", None);
    common::cleanup(&abi_mismatch);
    eprintln!("Selected-LLVM ABI rejection: {}", result.expect_err("an i32 payload cannot implement the actual U64 declaration"));

    let ordinary_source = r#"
module Fixture.Prims where
  import Data.Machine
  shifted :: U32 -> U32
  shifted value = value
"#;
    let changed_declaration = common::project("machine-proof-selected-llvm-declaration", &[
        ("Fixture.Prims.cinch", ordinary_source),
        ("Main.cinch", SELECTED_LLVM_SOURCE),
    ]);
    let result = common::drive(Mode::Check, &changed_declaration, "Main.cinch", None);
    common::cleanup(&changed_declaration);
    let error = result.expect_err("an ordinary same-unit declaration cannot reuse primitive authority");
    assert!(error.contains("Disproved"), "the actual ordinary body must be refuted: {error}");
    eprintln!("Changed-declaration false-body rejection: {error}");
}

const AES_MIX_LINEAR_SOURCE: &str = r#"
module Main where
  import Data.Machine
  import Data.Wide
  import Prim.Wide

  #[inline(always)]
  #[no-alloc]
  aes-xtime-na :: U128 -> U128
  aes-xtime-na v =
    let doubled = simd-u8x16-add v v in
    let high = simd-u8x16-cmpgt v (simd-u8x16-splat 127) in
    bit-xor-u128 doubled (bit-and-u128 high (simd-u8x16-splat 27))

  #[inline(always)]
  #[no-alloc]
  aes-mix-columns-na :: U128 -> U128
  aes-mix-columns-na v =
    let r1 = simd-u32x4-rotr v 8 in
    let r2 = simd-u32x4-rotr v 16 in
    let r3 = simd-u32x4-rotr v 24 in
    bit-xor-u128 (bit-xor-u128 (aes-xtime-na (bit-xor-u128 v r1)) r1) (bit-xor-u128 r2 r3)

  proof aes-mix-columns-linear ::
    (a :: U128) -> (b :: U128) ->
    Eq (aes-mix-columns-na (bit-xor-u128 a b)) (bit-xor-u128 (aes-mix-columns-na a) (aes-mix-columns-na b))
  aes-mix-columns-linear a b = by bv_decide

  main :: Int
  main = 0
"#;

#[test]
fn actual_universal_aes_mix_linearity_and_affine_mutant_use_checked_lrat() {
    let positive = common::project("machine-proof-aes-mix-linear", &[("Main.cinch", AES_MIX_LINEAR_SOURCE)]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual universal two-U128 MixColumns: {result:?}");

    let mutant = AES_MIX_LINEAR_SOURCE.replace(
        "(bit-xor-u128 r2 r3)",
        "(bit-xor-u128 r2 (bit-xor-u128 r3 (simd-u8x16-splat 1)))",
    );
    let negative = common::project("machine-proof-aes-mix-affine-mutant", &[("Main.cinch", &mutant)]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("an affine-mutated live AES body must not acquire linearity authority");
    assert!(error.contains("Disproved"), "the actual affine mutant must be refuted, not merely unsupported: {error}");
    eprintln!("Actual AES affine-mutant rejection: {error}");
}
