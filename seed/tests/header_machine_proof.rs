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

#[test]
fn numeric_if_joins_common_ranges_without_cross_buffer_equalities() {
    let source = r#"
module Main where
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.String

  minimum :: Bytes -> Bytes -> Nat
  minimum a b =
    let la = bytes-len-i64 a in
    let lb = bytes-len-i64 b in
    let lim = if lt-i64 la lb then la else lb in
    nat-from-i64 lim

  reverse-minimum :: Bytes -> Bytes -> Nat
  reverse-minimum a b =
    let la = bytes-len-i64 a in
    let lb = bytes-len-i64 b in
    let lim = if lt-i64 lb la then lb else la in
    nat-from-i64 lim

  with-literal :: Bool -> Bytes -> I64
  with-literal pick a =
    let la = bytes-len-i64 a in
    let value = if pick then la else 0 in
    wrapping-add-i64 value 1

  with-literal-first :: Bool -> Bytes -> I64
  with-literal-first pick a =
    let la = bytes-len-i64 a in
    let value = if pick then 0 else la in
    wrapping-add-i64 value 1

  main :: Int
  main =
    let a = string-to-bytes "abc" in
    let b = string-to-bytes "12345" in
    if nat-to-int (minimum a b) == 3 && nat-to-int (minimum b a) == 3
      && nat-to-int (reverse-minimum a b) == 3 && nat-to-int (reverse-minimum b a) == 3
      && eq-i64 (with-literal True a) 4 && eq-i64 (with-literal False a) 1
      && eq-i64 (with-literal-first True a) 1 && eq-i64 (with-literal-first False a) 4
    then 0 else 1
"#;
    let project = common::project("numeric-if-common-range", &[("Main.cinch", source)]);
    let result = common::drive(Mode::Run, &project, "Main.cinch", None);
    common::cleanup(&project);
    assert_eq!(result, Ok(0), "both actual length identities and literal carriers: {result:?}");

    let controls = [
        ("numeric-if-different-carrier", r#"
module Main where
  import Data.Bytes
  import Data.Machine
  bad :: Bool -> Bytes -> I64
  bad pick a =
    let la = bytes-len-i64 a in
    let value = if pick then la else (0 :: U64) in
    value
  main :: Int
  main = 0
"#),
        ("numeric-if-structural-bound", r#"
module Main where
  import Data.Bytes
  keep :: (n :: Nat) -> Bool -> refined (n <= bytes-len bytes) Bytes -> refined (n + 1 <= bytes-len out) Bytes
  keep n pick bytes =
    let out = if pick then bytes else bytes in
    out
  main :: Int
  main = 0
"#),
        ("numeric-if-later-write", r#"
module Main where
  accept :: forall r. using (j < m) => (m :: Mut r Nat) -> (j :: Nat) -> Unit -> Nat
  accept m j u = j
  use :: forall r. (m :: Mut r Nat) -> Bool -> (Unit ->{IO r} refined (p < m) Nat) -> (Unit ->{IO r} Unit) -> Unit ->{IO r} Nat
  use m pick provider writer u =
    let captured = if pick then provider u else provider u in
    accept m captured (writer u)
  main :: Int
  main = 0
"#),
    ];
    for (tag, control) in controls {
        let project = common::project(tag, &[("Main.cinch", control)]);
        let result = common::drive(Mode::Check, &project, "Main.cinch", None);
        common::cleanup(&project);
        let error = result.expect_err("the join must not change carriers, structural bounds, or write ordering");
        assert!(!error.contains("parse error"), "{tag} must reach its actual type/evidence check: {error}");
        if tag == "numeric-if-later-write" {
            assert!(error.contains("stale evidence"), "actual same-region write must invalidate the saved predicate: {error}");
        }
        eprintln!("{tag}: {error}");
    }

    let fresh = controls[2].1.replace("(writer u)", "()");
    let project = common::project("numeric-if-fresh-effect-result", &[("Main.cinch", &fresh)]);
    let result = common::drive(Mode::Check, &project, "Main.cinch", None);
    common::cleanup(&project);
    assert_eq!(result, Ok(0), "an actually fresh saved conditional result remains usable: {result:?}");

    let immutable = controls[2].1.replace("(m :: Mut r Nat)", "(m :: Nat)");
    let project = common::project("numeric-if-immutable-subject", &[("Main.cinch", &immutable)]);
    let result = common::drive(Mode::Check, &project, "Main.cinch", None);
    common::cleanup(&project);
    assert_eq!(result, Ok(0), "unrelated IO cannot invalidate an immutable Nat subject: {result:?}");

    let original_inline = controls[2].1.replace(
        "let captured = if pick then provider u else provider u in\n    accept m captured (writer u)",
        "accept m (provider u) (writer u)",
    );
    let plain_saved = controls[2].1.replace(
        "if pick then provider u else provider u", "provider u",
    );
    let forwarded_after_write = controls[2].1.replace(
        "accept m captured (writer u)",
        "let written = writer u in\n    let forwarded = captured in\n    accept m forwarded ()",
    );
    let future_entry_write = controls[2].1.replace(
        "accept m captured (writer u)",
        "let entered = accept m captured () in\n    accept m captured ()",
    );
    for (tag, source) in [
        ("numeric-if-original-inline-write", original_inline),
        ("numeric-if-plain-saved-write", plain_saved),
        ("numeric-if-forwarded-after-write", forwarded_after_write),
        ("numeric-if-future-entry-write", future_entry_write),
    ] {
        let project = common::project(tag, &[("Main.cinch", &source)]);
        let result = common::drive(Mode::Check, &project, "Main.cinch", None);
        common::cleanup(&project);
        let error = result.expect_err("saving or forwarding must not refresh a mutable observation");
        assert!(error.contains("stale evidence"), "{tag} must reach actual same-region invalidation: {error}");
        eprintln!("{tag}: {error}");
    }
}

#[test]
fn numeric_if_branch_locals_keep_actual_parent_scope() {
    let source = r#"
module Main where
  import Data.Bytes
  import Data.Nat
  import Data.String

  local-length :: Bool -> Nat
  local-length pick =
    let buffer = string-to-bytes "outer" in
    let result = if pick then (let buffer = string-to-bytes "x" in bytes-len-i64 buffer) else (let buffer = string-to-bytes "abc" in bytes-len-i64 buffer) in
    nat-from-i64 result

  main :: Int
  main = if nat-to-int (local-length True) == 1 && nat-to-int (local-length False) == 3 then 0 else 1
"#;
    let project = common::project("numeric-if-private-parent-scope", &[("Main.cinch", source)]);
    let result = common::drive(Mode::Run, &project, "Main.cinch", None);
    common::cleanup(&project);
    assert_eq!(result, Ok(0), "branch-local buffers keep actual identities and a common nonnegative range: {result:?}");

    let negative = r#"
module Main where
  import Data.Bytes
  import Data.Machine
  import Data.String

  require-same :: using (actual == expected) => (actual :: I64) -> (expected :: I64) -> I64
  require-same actual expected = actual

  cannot-alias :: Bool -> I64
  cannot-alias pick =
    let buffer = string-to-bytes "12" in
    let expected = bytes-len-i64 buffer in
    let result = if pick then (let buffer = string-to-bytes "x" in bytes-len-i64 buffer) else (let buffer = string-to-bytes "abc" in bytes-len-i64 buffer) in
    require-same result expected

  main :: Int
  main = 0
"#;
    let project = common::project("numeric-if-private-not-parent", &[("Main.cinch", negative)]);
    let result = common::drive(Mode::Check, &project, "Main.cinch", None);
    common::cleanup(&project);
    let error = result.expect_err("same spelling must not turn either private buffer into the parent buffer");
    assert!(error.contains("obligation") || error.contains("evidence"), "the actual unproved parent equality must refuse: {error}");
    eprintln!("private branch identity rejection: {error}");
}
