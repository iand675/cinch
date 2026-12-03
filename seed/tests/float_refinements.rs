//! Tier 1-2 IEEE-754 floating-point refinements: predicate implication lattice,
//! IEEE-accurate branch facts & conditional negation, soundness negative tests,
//! runtime narrowing / total conversions, `Data.Float` smart constructors, and
//! sound LLVM `nnan` fast-math flags.
//!
//! Routed through `common::source_frontend` and `common::run` so every test
//! runs on both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::{check_sources, emit_ir, run_source};

// LLVM's quoted global names may escape every UTF-8 byte. Compare actual
// identifiers, not one backend's textual spelling.
fn readable_ir(ir: &str) -> String {
    let bytes = ir.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    let mut global = false;
    while at < bytes.len() {
        if !global && bytes[at..].starts_with(b"@\"") {
            out.extend_from_slice(b"@\"");
            global = true;
            at += 2;
        } else if global && bytes[at] == b'\\' && at + 2 < bytes.len() {
            let digit = |b: u8| (b as char).to_digit(16);
            if let (Some(high), Some(low)) = (digit(bytes[at + 1]), digit(bytes[at + 2])) {
                out.push((high * 16 + low) as u8);
                at += 3;
            } else {
                out.push(bytes[at]);
                at += 1;
            }
        } else {
            if global && bytes[at] == b'"' {
                global = false;
            }
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).expect("LLVM global identities are UTF-8")
}

fn float_implementation_ir(source_ir: &str) -> std::borrow::Cow<'_, str> {
    if std::env::var_os("CINCH_TEST_COMPILER").is_none_or(|path| path.is_empty()) {
        return std::borrow::Cow::Borrowed(source_ir);
    }
    use sha2::{Digest, Sha256};
    let path = std::env::var_os("CINCH_TEST_LIBRARY_IR")
        .expect("selected frontend must expose its admitted provider LLVM IR");
    let expected = std::env::var("CINCH_TEST_LIBRARY_IR_SHA256")
        .expect("selected frontend must expose the receipt's provider IR digest");
    let bytes = std::fs::read(path).expect("read admitted provider LLVM IR");
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected, "provider IR must match its receipt");
    std::borrow::Cow::Owned(String::from_utf8(bytes).expect("provider LLVM IR is UTF-8"))
}

fn assert_float_implementations(source_ir: &str, refined: &str, width: u8) {
    let implementations = readable_ir(&float_implementation_ir(source_ir));
    let scalar = if width == 32 { "float" } else { "double" };
    for (name, opcode) in [("add", "fadd"), ("sub", "fsub"), ("mul", "fmul"), ("div", "fdiv")] {
        let instruction = format!("{opcode} nnan {scalar}");
        let global = format!("{name}-finite-f{width}");
        let encoded = global.replace('-', "$2d");
        let body = if refined.contains(&instruction) {
            refined
        } else {
            extract_ir_function(&implementations, &global)
                .or_else(|| extract_ir_function(&implementations, &encoded))
                .unwrap_or_else(|| panic!("missing actual admitted implementation of {global}"))
        };
        assert!(body.contains(&instruction), "{global} must emit {instruction}:\n{body}");
        assert!(
            !body.contains("ninf") && !body.contains("reassoc") && !body.contains("contract"),
            "{global} may overflow and must not strengthen its flags:\n{body}"
        );
    }
}

#[test]
fn float_implication_lattice_and_literals_accepted() {
    let src = r#"
module Main where
  -- InRange -> Finite -> NotNaN
  inrange-to-finite :: InRange (-10) 10 F64 -> Finite F64
  inrange-to-finite x = x

  finite-to-not-nan :: Finite F64 -> NotNaN F64
  finite-to-not-nan x = x

  inrange-to-not-nan :: InRange (-10) 10 F64 -> NotNaN F64
  inrange-to-not-nan x = x

  -- Positive -> NonNegative, NonZero, NotNaN
  pos-to-nonneg :: refined (Positive x) F64 -> refined (NonNegative r) F64
  pos-to-nonneg x = x

  pos-to-nonzero :: refined (Positive x) F64 -> NonZero F64
  pos-to-nonzero x = x

  pos-to-not-nan :: refined (Positive x) F64 -> NotNaN F64
  pos-to-not-nan x = x

  -- NonNegative -> NotNaN, NonZero -> NotNaN
  nonneg-to-not-nan :: refined (NonNegative x) F64 -> NotNaN F64
  nonneg-to-not-nan x = x

  nonzero-to-not-nan :: NonZero F64 -> NotNaN F64
  nonzero-to-not-nan x = x

  -- Positive/NonNegative/NonZero from InRange bounds
  inrange-pos :: InRange 1 10 F64 -> refined (Positive r) F64
  inrange-pos x = x

  inrange-nonneg :: InRange 0 10 F64 -> refined (NonNegative r) F64
  inrange-nonneg x = x

  inrange-neg-nonzero :: InRange (-10) (-1) F64 -> NonZero F64
  inrange-neg-nonzero x = x

  -- Interval containment (real-line bounds)
  widen-f64 :: InRange 2 8 F64 -> InRange 0 10 F64
  widen-f64 x = x

  widen-f32 :: InRange 2 8 F32 -> InRange 0 10 F32
  widen-f32 x = x

  -- F32 lattice parity
  f32-inrange-to-pos :: InRange 1 5 F32 -> refined (Positive r) F32
  f32-inrange-to-pos x = x

  f32-pos-to-nonzero :: refined (Positive x) F32 -> NonZero F32
  f32-pos-to-nonzero x = x

  f32-finite-to-not-nan :: Finite F32 -> NotNaN F32
  f32-finite-to-not-nan x = x

  -- Float literals statically checked against refined float types
  lit-inrange :: InRange 1 2 F64
  lit-inrange = 1.5

  lit-positive :: refined (Positive r) F64
  lit-positive = 0.25

  lit-nonneg-zero :: refined (NonNegative r) F64
  lit-nonneg-zero = 0.0

  lit-finite :: Finite F64
  lit-finite = -3.5

  lit-nonzero :: NonZero F64
  lit-nonzero = -0.5

  lit-f32-range :: InRange 0 1 F32
  lit-f32-range = 0.5

  main :: Int
  main = 0
"#;
    check_sources(src, "float_lattice.cinch")
        .expect("Tier 1-2 float refinement lattice and literal checks should succeed");
}

#[test]
fn ieee_branch_facts_and_conditional_negation() {
    let src = r#"
module Main where
  need-not-nan :: using (NotNaN x) => (x :: F64) -> F64
  need-not-nan x = x

  need-finite :: using (Finite x) => (x :: F64) -> F64
  need-finite x = x

  need-pos :: using (Positive x) => (x :: F64) -> F64
  need-pos x = x

  need-nonneg :: using (NonNegative x) => (x :: F64) -> F64
  need-nonneg x = x

  need-ge :: using (x >= y) => (x :: F64) -> (y :: F64) -> F64
  need-ge x y = x

  need-gt :: using (x > y) => (x :: F64) -> (y :: F64) -> F64
  need-gt x y = x

  -- `is-finite-f64 x` supplies `Finite x` and `NotNaN x`
  branch-finite :: F64 -> F64
  branch-finite x = if is-finite-f64 x then need-not-nan (need-finite x) else 0.0

  -- `not (is-na-nf64 x)` supplies `NotNaN x`
  branch-not-na-n :: F64 -> F64
  branch-not-na-n x = if not (is-na-nf64 x) then need-not-nan x else 0.0

  -- IEEE 754: `x == x` holds iff `NotNaN x`
  branch-self-eq :: F64 -> F64
  branch-self-eq x = if feq-f64 x x then need-not-nan x else 0.0

  -- Ordered comparisons bind both ordering and `NotNaN`
  branch-gt-zero :: F64 -> F64
  branch-gt-zero x = if fgt-f64 x 0.0 then need-nonneg (need-pos x) else 0.0

  branch-ge-zero :: F64 -> F64
  branch-ge-zero x = if fge-f64 x 0.0 then need-not-nan (need-nonneg x) else 0.0

  branch-lt-pair :: F64 -> F64 -> F64
  branch-lt-pair x y = if flt-f64 x y then let _ = need-not-nan x in need-not-nan y else 0.0

  -- IEEE conditional negation: `not (x < y)` implies `x >= y` ONLY when both
  -- operands are already known `NotNaN`!
  branch-not-lt-with-not-nan :: using (NotNaN x, NotNaN y) => (x :: F64) -> (y :: F64) -> F64
  branch-not-lt-with-not-nan x y = if flt-f64 x y then y else need-ge x y

  branch-not-le-with-not-nan :: using (NotNaN x, NotNaN y) => (x :: F64) -> (y :: F64) -> F64
  branch-not-le-with-not-nan x y = if fle-f64 x y then y else need-gt x y

  -- F32 branch facts parity
  need-not-nan-f32 :: using (NotNaN x) => (x :: F32) -> F32
  need-not-nan-f32 x = x

  branch-f32 :: F32 -> F32
  branch-f32 x = if feq-f32 x x then need-not-nan-f32 x else 0.0

  main :: Int
  main = 0
"#;
    check_sources(src, "float_branches.cinch")
        .expect("IEEE branch facts and conditional negation under NotNaN should succeed");
}

#[test]
fn float_arithmetic_closure_and_total_conversions_accepted() {
    let src = r#"
module Main where
  need-not-nan :: using (NotNaN x) => (x :: F64) -> F64
  need-not-nan x = x

  need-finite :: using (Finite x) => (x :: F64) -> F64
  need-finite x = x

  need-nonneg :: using (NonNegative x) => (x :: F64) -> F64
  need-nonneg x = x

  -- Explicit `*-finite-f64` primitives produce `NotNaN`
  sum-finite :: Finite F64 -> Finite F64 -> NotNaN F64
  sum-finite x y = add-finite-f64 x y

  diff-finite :: Finite F64 -> Finite F64 -> NotNaN F64
  diff-finite x y = sub-finite-f64 x y

  prod-finite :: Finite F64 -> Finite F64 -> NotNaN F64
  prod-finite x y = mul-finite-f64 x y

  quot-finite :: Finite F64 -> refined (Finite d && NonZero d) F64 -> NotNaN F64
  quot-finite x d = div-finite-f64 x d

  -- Ordinary `add/sub/mul/div-f64` on `Finite` operands also establish `NotNaN`
  sum-let :: using (Finite x, Finite y) => (x :: F64) -> (y :: F64) -> F64
  sum-let x y = let z = add-f64 x y in need-not-nan z

  diff-let :: using (Finite x, Finite y) => (x :: F64) -> (y :: F64) -> F64
  diff-let x y = let z = sub-f64 x y in need-not-nan z

  prod-let :: using (Finite x, Finite y) => (x :: F64) -> (y :: F64) -> F64
  prod-let x y = let z = mul-f64 x y in need-not-nan z

  quot-let :: using (Finite x, Finite d, NonZero d) => (x :: F64) -> (d :: F64) -> F64
  quot-let x d = let z = div-f64 x d in need-not-nan z

  -- Unary operations: `neg` preserves `Finite`/`NotNaN`; `abs` gives `NonNegative`/`Finite`;
  -- `sqrt` on `NonNegative` gives `NonNegative` (and `Finite` when input is `Finite`).
  unary-facts :: using (Finite x) => (x :: F64) -> F64
  unary-facts x =
    let a = neg-f64 x in
    let b = abs-f64 a in
    let c = sqrt-f64 b in
    let _ = need-finite a in
    let _ = need-nonneg b in
    let _ = need-finite b in
    let _ = need-nonneg c in
    need-finite c

  -- Total UB-free float-to-integer conversions under `InRange`
  to-i32 :: InRange (-1000) 1000 F64 -> I32
  to-i32 x = f64-to-i32 x

  to-i64 :: InRange (-1000000) 1000000 F64 -> I64
  to-i64 x = f64-to-i64 x

  to-u32 :: InRange 0 1000 F64 -> U32
  to-u32 x = f64-to-u32 x

  f32-to-int :: InRange (-500) 500 F32 -> I32
  f32-to-int x = f32-to-i32 x

  main :: Int
  main = 0
"#;
    check_sources(src, "float_ops_conversions.cinch")
        .expect("float arithmetic closure and total InRange conversions should succeed");
}

#[test]
fn ieee_soundness_negative_cases_rejected() {
    let cases: &[(&str, &str)] = &[
        (
            "not (x < y) without NotNaN must NOT prove x >= y",
            r#"
module Main where
  need-ge :: using (x >= y) => (x :: F64) -> (y :: F64) -> F64
  need-ge x y = x

  bad :: F64 -> F64 -> F64
  bad x y = if flt-f64 x y then y else need-ge x y

  main :: Int
  main = 0
"#,
        ),
        (
            "not (x < y) with only one NotNaN must NOT prove x >= y",
            r#"
module Main where
  need-ge :: using (x >= y) => (x :: F64) -> (y :: F64) -> F64
  need-ge x y = x

  bad :: using (NotNaN x) => (x :: F64) -> (y :: F64) -> F64
  bad x y = if flt-f64 x y then y else need-ge x y

  main :: Int
  main = 0
"#,
        ),
        (
            "not (x <= y) without NotNaN must NOT prove x > y",
            r#"
module Main where
  need-gt :: using (x > y) => (x :: F64) -> (y :: F64) -> F64
  need-gt x y = x

  bad :: F64 -> F64 -> F64
  bad x y = if fle-f64 x y then y else need-gt x y

  main :: Int
  main = 0
"#,
        ),
        (
            "Finite + Finite must NOT claim Finite (overflow to ±Inf)",
            r#"
module Main where
  need-finite :: using (Finite z) => (z :: F64) -> F64
  need-finite z = z

  bad :: using (Finite x, Finite y) => (x :: F64) -> (y :: F64) -> F64
  bad x y = let z = add-f64 x y in need-finite z

  main :: Int
  main = 0
"#,
        ),
        (
            "add-finite-f64 result must NOT claim Finite",
            r#"
module Main where
  bad :: Finite F64 -> Finite F64 -> Finite F64
  bad x y = add-finite-f64 x y

  main :: Int
  main = 0
"#,
        ),
        (
            "NotNaN - NotNaN must NOT claim NotNaN (Inf - Inf = NaN)",
            r#"
module Main where
  need-not-nan :: using (NotNaN z) => (z :: F64) -> F64
  need-not-nan z = z

  bad :: using (NotNaN x, NotNaN y) => (x :: F64) -> (y :: F64) -> F64
  bad x y = let z = sub-f64 x y in need-not-nan z

  main :: Int
  main = 0
"#,
        ),
        (
            "Finite / Finite without NonZero divisor must NOT claim NotNaN (0.0 / 0.0 = NaN)",
            r#"
module Main where
  need-not-nan :: using (NotNaN z) => (z :: F64) -> F64
  need-not-nan z = z

  bad :: using (Finite x, Finite y) => (x :: F64) -> (y :: F64) -> F64
  bad x y = let z = div-f64 x y in need-not-nan z

  main :: Int
  main = 0
"#,
        ),
        (
            "Positive F64 must NOT imply Finite F64 (+Inf is Positive)",
            r#"
module Main where
  bad :: refined (Positive x) F64 -> Finite F64
  bad x = x

  main :: Int
  main = 0
"#,
        ),
        (
            "float strict inequality x > 0 must NOT imply x >= 1 (0.5 is a counterexample)",
            r#"
module Main where
  bad :: refined (x > 0) F64 -> refined (r >= 1) F64
  bad x = x

  main :: Int
  main = 0
"#,
        ),
        (
            "InRange 0 10 F64 must NOT imply Positive F64",
            r#"
module Main where
  bad :: InRange 0 10 F64 -> refined (Positive r) F64
  bad x = x

  main :: Int
  main = 0
"#,
        ),
        (
            "InRange 0 10 F64 must NOT narrow to InRange 2 8 F64",
            r#"
module Main where
  bad :: InRange 0 10 F64 -> InRange 2 8 F64
  bad x = x

  main :: Int
  main = 0
"#,
        ),
        (
            "raw F64 rejected where NotNaN F64 is expected",
            r#"
module Main where
  need :: NotNaN F64 -> F64
  need x = unrefine x

  bad :: F64 -> F64
  bad x = need x

  main :: Int
  main = 0
"#,
        ),
        (
            "raw F64 rejected where Finite F64 is expected",
            r#"
module Main where
  need :: Finite F64 -> F64
  need x = unrefine x

  bad :: F64 -> F64
  bad x = need x

  main :: Int
  main = 0
"#,
        ),
        (
            "float literal 0.0 rejected for Positive F64",
            r#"
module Main where
  bad :: refined (Positive r) F64
  bad = 0.0

  main :: Int
  main = 0
"#,
        ),
        (
            "float literal -0.5 rejected for NonNegative F64",
            r#"
module Main where
  bad :: refined (NonNegative r) F64
  bad = -0.5

  main :: Int
  main = 0
"#,
        ),
        (
            "float literal 1.5 rejected for InRange 0 1 F64",
            r#"
module Main where
  bad :: InRange 0 1 F64
  bad = 1.5

  main :: Int
  main = 0
"#,
        ),
        (
            "f64-to-i64 rejects Finite F64 without InRange",
            r#"
module Main where
  bad :: Finite F64 -> I64
  bad x = f64-to-i64 x

  main :: Int
  main = 0
"#,
        ),
        (
            "f64-to-u32 rejects negative lower bound InRange (-10) 10 F64",
            r#"
module Main where
  bad :: InRange (-10) 10 F64 -> U32
  bad x = f64-to-u32 x

  main :: Int
  main = 0
"#,
        ),
        (
            "F32 underflow to zero must NOT justify a NonZero division result",
            r#"
module Main where
  need :: NotNaN F32 -> F32
  need x = unrefine x

  bad :: F32
  bad = let z = div-f32 0.0 0.00000000000000000000000000000000000000000000000001 in need z

  main :: Int
  main = 0
"#,
        ),
        (
            "F64 integer upper endpoint rounds out of I64 range",
            r#"
module Main where
  bad :: I64
  bad = f64-to-i64 9223372036854775807.0
  main :: Int
  main = 0
"#,
        ),
        (
            "F32 integer upper endpoint rounds out of I32 range",
            r#"
module Main where
  bad :: I32
  bad = f32-to-i32 2147483647.0
  main :: Int
  main = 0
"#,
        ),
        (
            "IEEE inequality against zero alone does not exclude NaN",
            r#"
module Main where
  need :: using (NonZero x) => (x :: F64) -> F64
  need x = x
  bad :: F64 -> F64
  bad x = if fne-f64 x 0.0 then need x else 0.0
  main :: Int
  main = 0
"#,
        ),
        (
            "negative zero is not NonZero",
            r#"
module Main where
  bad :: NonZero F64
  bad = -0.0
  main :: Int
  main = 0
"#,
        ),
        (
            "dependent float weakening preserves caller value identities",
            r#"
module Main where
  bad :: (x :: F64) -> (y :: F64) -> refined (v == x) F64 -> refined (r == y) F64
  bad x y value = value
  main :: Int
  main = 0
"#,
        ),
        (
            "generic NotNaN alias rejects a concrete integer carrier",
            r#"
module Main where
  bad :: NotNaN Int
  bad = 1
  main :: Int
  main = 0
"#,
        ),
        (
            "generic Finite alias rejects a concrete boolean carrier",
            r#"
module Main where
  bad :: Finite Bool
  bad = True
  main :: Int
  main = 0
"#,
        ),
        (
            "a same-spelled user operator cannot claim primitive closure",
            r#"
module Main where
  add-f64 :: F64 -> F64 -> F64
  add-f64 x y = div-f64 0.0 0.0
  bad :: using (Finite x, Finite y) => (x :: F64) -> (y :: F64) -> NotNaN F64
  bad x y = add-f64 x y
  main :: Int
  main = 0
"#,
        ),
    ];

    for (name, src) in cases {
        let result = check_sources(src, "float_negative.cinch");
        assert!(
            result.is_err(),
            "IEEE soundness negative case MUST be rejected: {name}"
        );
    }
}

#[test]
fn float_refinements_runtime_narrowing_and_conversions() {
    let src = r#"
module Main where
  check-f64-class :: F64 -> Bool -> Bool -> Bool -> Bool -> Bool -> Bool
  check-f64-class x want-nn want-fin want-nz want-pos want-nonneg =
    let ok1 = (case decide (NotNaN x) of Yes _ -> True; No _ -> False) == want-nn in
    let ok2 = (case decide (Finite x) of Yes _ -> True; No _ -> False) == want-fin in
    let ok3 = (case decide (NonZero x) of Yes _ -> True; No _ -> False) == want-nz in
    let ok4 = (case decide (Positive x) of Yes _ -> True; No _ -> False) == want-pos in
    let ok5 = (case decide (NonNegative x) of Yes _ -> True; No _ -> False) == want-nonneg in
    ok1 && ok2 && ok3 && ok4 && ok5

  check-f32-class :: F32 -> Bool -> Bool -> Bool -> Bool -> Bool -> Bool
  check-f32-class x want-nn want-fin want-nz want-pos want-nonneg =
    let ok1 = (case decide (NotNaN x) of Yes _ -> True; No _ -> False) == want-nn in
    let ok2 = (case decide (Finite x) of Yes _ -> True; No _ -> False) == want-fin in
    let ok3 = (case decide (NonZero x) of Yes _ -> True; No _ -> False) == want-nz in
    let ok4 = (case decide (Positive x) of Yes _ -> True; No _ -> False) == want-pos in
    let ok5 = (case decide (NonNegative x) of Yes _ -> True; No _ -> False) == want-nonneg in
    ok1 && ok2 && ok3 && ok4 && ok5

  safe-to-i64 :: F64 -> Option I64
  safe-to-i64 x =
    case decide (-1000 <= x && x <= 1000) of
      Yes _ -> Some (f64-to-i64 x)
      No _ -> None

  main :: Int
  main =
    let pos-zero = 0.0 in
    let neg-zero = f64-from-bits 9223372036854775808 in
    let pos-val = 3.75 in
    let neg-val = -2.25 in
    let pos-inf = f64-from-bits 9218868437227405312 in
    let neg-inf = f64-from-bits 18442240474082181120 in
    let qnan = f64-from-bits 9221120237041090561 in
    -- IEEE edge cases for F64:
    --   +0.0:  NotNaN, Finite, !NonZero, !Positive, NonNegative
    --   -0.0:  NotNaN, Finite, !NonZero, !Positive, NonNegative
    --   +3.75: NotNaN, Finite,  NonZero,  Positive, NonNegative
    --   -2.25: NotNaN, Finite,  NonZero, !Positive, !NonNegative
    --   +Inf:  NotNaN, !Finite, NonZero,  Positive, NonNegative
    --   -Inf:  NotNaN, !Finite, NonZero, !Positive, !NonNegative
    --   NaN:   all False
    let c1 = check-f64-class pos-zero True  True  False False True in
    let c2 = check-f64-class neg-zero True  True  False False True in
    let c3 = check-f64-class pos-val  True  True  True  True  True in
    let c4 = check-f64-class neg-val  True  True  True  False False in
    let c5 = check-f64-class pos-inf  True  False True  True  True in
    let c6 = check-f64-class neg-inf  True  False True  False False in
    let c7 = check-f64-class qnan     False False False False False in
    -- F32 edge cases: -0.0, +1.5, +Inf, NaN
    let f32-neg-zero = f32-from-bits 2147483648 in
    let f32-pos-inf = f32-from-bits 2139095040 in
    let f32-nan = f32-from-bits 2143289344 in
    let f1 = check-f32-class f32-neg-zero True  True  False False True in
    let f2 = check-f32-class (1.5 :: F32) True  True  True  True  True in
    let f3 = check-f32-class f32-pos-inf  True  False True  True  True in
    let f4 = check-f32-class f32-nan      False False False False False in
    -- Refined arithmetic & total conversions
    let a = (6.0 :: Finite F64) in
    let b = (2.0 :: Finite F64) in
    let s = unrefine (add-finite-f64 a b) in
    let d = unrefine (sub-finite-f64 a b) in
    let p = unrefine (mul-finite-f64 a b) in
    let arith-ok = feq-f64 s 8.0 && feq-f64 d 4.0 && feq-f64 p 12.0 in
    let i1 = f64-to-i32 (42.9 :: InRange (-100) 100 F64) in
    let i2 = f64-to-i64 (-17.8 :: InRange (-100) 100 F64) in
    let u1 = f64-to-u32 (99.4 :: InRange 0 100 F64) in
    let i3 = f32-to-i32 (-7.5 :: InRange (-100) 100 F32) in
    let opt-ok = (case (safe-to-i64 123.4, safe-to-i64 qnan, safe-to-i64 pos-inf) of
      (Some v, None, None) -> eq-i64 v 123
      _ -> False) in
    let conv-ok = eq-i32 i1 42 && eq-i64 i2 (-17) && eq-u32 u1 99 && eq-i32 i3 (-7) && opt-ok in
    let min64 = f64-to-i64 (-9223372036854775808.0) in
    let max64 = f64-to-i64 9223372036854774784.0 in
    let min32 = f32-to-i32 (-2147483648.0) in
    let max32 = f32-to-i32 2147483520.0 in
    let maxu32 = f64-to-u32 4294967295.0 in
    let bounds-ok = eq-i64 min64 (-9223372036854775808) && eq-i64 max64 9223372036854774784 && eq-i32 min32 (-2147483648) && eq-i32 max32 2147483520 && eq-u32 maxu32 4294967295 in
    if c1 && c2 && c3 && c4 && c5 && c6 && c7 && f1 && f2 && f3 && f4 && arith-ok && conv-ok && bounds-ok then 0 else 1
"#;
    let code = run_source(src)
        .expect("runtime float refinement decisions and total conversions should run");
    assert_eq!(code, 0, "float refinement runtime verification failed");
}

#[test]
fn data_float_smart_constructors_and_types_run() {
    let main_src = r#"
module Main where
  import Data.Float

  is-some :: forall a. Option a -> Bool
  is-some opt = case opt of
    Some _ -> True
    None -> False

  need-not-nan :: using (NotNaN x) => (x :: F64) -> F64
  need-not-nan x = x

  branch-is-nan :: F64 -> F64
  branch-is-nan x = if not (is-nan-f64 x) then need-not-nan x else 0.0

  pos-to-nonneg :: Positive F64 -> NonNegative F64
  pos-to-nonneg x = x

  main :: Int
  main =
    let qnan = nan-f64 in
    let pinf = inf-f64 1 in
    let nzero = f64-from-bits 9223372036854775808 in
    let ok1 = is-some (not-nan-f64 1.5) && not (is-some (not-nan-f64 qnan)) in
    let ok2 = is-some (finite-f64 1.5) && not (is-some (finite-f64 pinf)) in
    let ok3 = is-some (non-zero-f64 (-1.0)) && not (is-some (non-zero-f64 nzero)) in
    let ok4 = is-some (positive-f64 0.5) && not (is-some (positive-f64 0.0)) && is-some (positive-f64 pinf) in
    let ok5 = is-some (non-negative-f64 nzero) && not (is-some (non-negative-f64 (-0.5))) && not (is-some (non-negative-f64 qnan)) in
    let ok6 = is-some (positive-f32 (1.0 :: F32)) && is-some (non-negative-f32 (0.0 :: F32)) && is-some (finite-f32 (2.0 :: F32)) && is-some (non-zero-f32 (-1.0 :: F32)) && is-some (not-nan-f32 (0.0 :: F32)) in
    let ok7 = (case positive-f64 2.5 of
      Some p -> feq-f64 (unrefine (pos-to-nonneg p)) 2.5
      None -> False) in
    let ok8 = feq-f64 (branch-is-nan 4.0) 4.0 && feq-f64 (branch-is-nan qnan) 0.0 in
    if ok1 && ok2 && ok3 && ok4 && ok5 && ok6 && ok7 && ok8 then 0 else 1
"#;
    let dir = common::project(
        "data_float_refinements",
        &[
            ("Data.Float.cinch", include_str!("../prelude/Data/Float.cinch")),
            ("Main.cinch", main_src),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0, "Data.Float smart constructors should pass");
    common::cleanup(&dir);
}

fn extract_ir_function<'a>(ir: &'a str, needle: &str) -> Option<&'a str> {
    let mut start = 0;
    for line in ir.split_inclusive('\n') {
        if line.trim_start().starts_with("define ") && line.contains(needle) {
            let rest = &ir[start..];
            let end = rest.find("\n}\n")? + 3;
            return Some(&rest[..end]);
        }
        start += line.len();
    }
    None
}

#[test]
fn sound_llvm_nnan_emitted_only_for_refined_float_ops() {
    let unrefined = r#"
module Main where
  raw-ops :: F64 -> F64 -> F64
  raw-ops x y = add-f64 (mul-f64 x y) (sub-f64 x y)

  main :: Int
  main =
    let r = raw-ops 2.0 3.0 in
    if feq-f64 r 5.0 then 0 else 1
"#;
    let ir_raw = readable_ir(&emit_ir(unrefined).expect("emit IR for unrefined F64 ops"));
    let raw_fn = extract_ir_function(&ir_raw, "raw-ops")
        .or_else(|| extract_ir_function(&ir_raw, "raw$2dops"))
        .expect("raw-ops function should appear in emitted IR");
    assert!(
        !raw_fn.contains("nnan")
            && !raw_fn.contains("finite-f64")
            && !raw_fn.contains("finite$2df64"),
        "unrefined F64 arithmetic must NOT emit `nnan` or call `*-finite-f64`; got:\n{raw_fn}"
    );
    assert!(
        !raw_fn.contains("ninf") && !raw_fn.contains("reassoc") && !raw_fn.contains("contract"),
        "unrefined F64 arithmetic must NOT emit `ninf`, `reassoc`, or `contract`; got:\n{raw_fn}"
    );

    // Refined `Finite` operands on ordinary `add-f64`/`sub-f64`/`mul-f64` and
    // `Finite && NonZero` divisor on `div-f64` automatically emit sound `nnan`
    // (and NEVER `reassoc`, `contract`, or `ninf`).
    let refined = r#"
module Main where
  refined-ops :: using (Finite x, Finite y, NonZero y) => (x :: F64) -> (y :: F64) -> F64
  refined-ops x y =
    let a = add-f64 x y in
    let b = sub-f64 x y in
    let c = mul-f64 x y in
    let d = div-f64 x y in
    add-f64 (add-f64 a b) (add-f64 c d)

  main :: Int
  main =
    let r = refined-ops 6.0 2.0 in
    if feq-f64 r 27.0 then 0 else 1
"#;
    let ir_ref = readable_ir(&emit_ir(refined).expect("emit IR for refined Finite F64 ops"));
    let ref_fn = extract_ir_function(&ir_ref, "refined-ops")
        .or_else(|| extract_ir_function(&ir_ref, "refined$2dops"))
        .expect("refined-ops function should appear in emitted IR");
    let uses_finite_ops = (ref_fn.contains("add-finite-f64") || ref_fn.contains("add$2dfinite$2df64"))
        && (ref_fn.contains("sub-finite-f64") || ref_fn.contains("sub$2dfinite$2df64"))
        && (ref_fn.contains("mul-finite-f64") || ref_fn.contains("mul$2dfinite$2df64"))
        && (ref_fn.contains("div-finite-f64") || ref_fn.contains("div$2dfinite$2df64"));
    let inlines_nnan = ref_fn.contains("fadd nnan double")
        && ref_fn.contains("fsub nnan double")
        && ref_fn.contains("fmul nnan double")
        && ref_fn.contains("fdiv nnan double");
    assert!(
        uses_finite_ops || inlines_nnan,
        "refined Finite F64 arithmetic should lower through `*-finite-f64` / `nnan`; got:\n{ref_fn}"
    );
    assert_float_implementations(&ir_ref, ref_fn, 64);
    for line in ir_ref.lines() {
        let trimmed = line.trim();
        if trimmed.contains("fadd ") || trimmed.contains("fsub ") || trimmed.contains("fmul ") || trimmed.contains("fdiv ") {
            assert!(
                !trimmed.contains("reassoc") && !trimmed.contains("contract") && !trimmed.contains("ninf"),
                "sound float fast-math must NEVER emit `reassoc`, `contract`, or unsound `ninf`: {trimmed}"
            );
        }
    }
}

#[test]
fn f32_rounded_zero_division_keeps_ieee_nan_and_no_fast_math() {
    let src = r#"
module Main where
  rounded-zero :: F32
  rounded-zero = div-f32 0.0 0.00000000000000000000000000000000000000000000000001
  main :: Int
  main = if is-na-nf32 rounded-zero then 0 else 1
"#;
    let ir = readable_ir(&emit_ir(src).expect("emit F32 division by an underflowed literal"));
    let body = extract_ir_function(&ir, "rounded-zero")
        .or_else(|| extract_ir_function(&ir, "rounded$2dzero"))
        .expect("rounded-zero must appear in emitted IR");
    assert!(
        !body.contains("nnan") && !body.contains("finite-f32") && !body.contains("finite$2df32"),
        "rounded-zero divisor must never justify nnan:\n{body}"
    );
    assert_eq!(run_source(src).expect("run F32 rounded-zero division"), 0);
}

#[test]
fn float_subnormal_boundaries_and_f32_closure() {
    let src = r#"
module Main where
  import Data.Machine (add-f32 as sum32)
  positive-sub32 :: F32 -> Bool
  positive-sub32 x = case decide (Finite x && Positive x && NonZero x) of
    Yes _ -> True
    No _ -> False
  negative-sub32 :: F32 -> Bool
  negative-sub32 x = case decide (Finite x && NonZero x && Not (NonNegative x)) of
    Yes _ -> True
    No _ -> False
  positive-sub64 :: F64 -> Bool
  positive-sub64 x = case decide (Finite x && Positive x && NonZero x) of
    Yes _ -> True
    No _ -> False
  negative-sub64 :: F64 -> Bool
  negative-sub64 x = case decide (Finite x && NonZero x && Not (NonNegative x)) of
    Yes _ -> True
    No _ -> False

  need-not-nan32 :: using (NotNaN x) => (x :: F32) -> F32
  need-not-nan32 x = x
  refined32 :: using (Finite x, Finite y, NonZero y) => (x :: F32) -> (y :: F32) -> F32
  refined32 x y =
    let a = sum32 x y in
    let b = sub-f32 x y in
    let c = mul-f32 x y in
    let d = div-f32 x y in
    add-f32 (add-f32 (need-not-nan32 a) (need-not-nan32 b)) (add-f32 (need-not-nan32 c) (need-not-nan32 d))
  raw32 :: F32 -> F32 -> F32
  raw32 x y = div-f32 (mul-f32 x y) (sub-f32 x y)

  main :: Int
  main =
    let p32 = f32-from-bits 1 in
    let n32 = f32-from-bits 2147483649 in
    let p64 = f64-from-bits 1 in
    let n64 = f64-from-bits 9223372036854775809 in
    let low32 = mul-f32 p32 (0.5 :: F32) in
    let low64 = mul-f64 p64 0.5 in
    let zero32 = (case decide (NonZero low32) of Yes _ -> False; No _ -> True) in
    let zero64 = (case decide (NonZero low64) of Yes _ -> False; No _ -> True) in
    let arithmetic = feq-f32 (refined32 6.0 2.0) 27.0 && feq-f32 (raw32 6.0 2.0) 3.0 in
    if positive-sub32 p32 && negative-sub32 n32 && positive-sub64 p64 && negative-sub64 n64 && zero32 && zero64 && arithmetic then 0 else 1
"#;
    let ir = readable_ir(&emit_ir(src).expect("emit F32 refinement closure and subnormal decisions"));
    let refined = extract_ir_function(&ir, "refined32").expect("refined32 appears in IR");
    let raw = extract_ir_function(&ir, "raw32").expect("raw32 appears in IR");
    assert!(
        !raw.contains("nnan") && !raw.contains("ninf")
            && !raw.contains("finite-f32") && !raw.contains("finite$2df32"),
        "raw F32 operations must retain IEEE semantics:\n{raw}"
    );
    let finite_calls = ["add", "sub", "mul", "div"].iter().all(|op| {
        refined.contains(&format!("{op}-finite-f32")) || refined.contains(&format!("{op}$2dfinite$2df32"))
    });
    let inline_ops = ["fadd", "fsub", "fmul", "fdiv"].iter()
        .all(|op| refined.contains(&format!("{op} nnan float")));
    assert!(finite_calls || inline_ops, "all four F32 operations need justified nnan:\n{refined}");
    assert_float_implementations(&ir, refined, 32);
    for line in ir.lines().filter(|line| ["fadd ", "fsub ", "fmul ", "fdiv "].iter().any(|op| line.contains(op))) {
        assert!(
            !line.contains("ninf") && !line.contains("reassoc") && !line.contains("contract"),
            "finite F32 operands do not justify finite results: {line}"
        );
    }
    assert_eq!(run_source(src).expect("run smallest subnormal boundaries"), 0);
}

#[test]
fn finite_class_identity_survives_float_predicate_names() {
    let main = r#"
module Main where
  import Data.Finite
  import Data.Finite as Domains
  import Data.Finite (Finite as Domain, enumerate as values)
  import Data.Machine (Finite as FiniteFloat)

  direct :: forall a. using (d :: Finite a) => Unit -> List a
  direct u = enumerate u
  qualified :: forall a. using (d :: Domains.Finite a) => Unit -> List a
  qualified u = Domains.enumerate u
  aliased :: forall a. using (d :: Domain a) => Unit -> List a
  aliased u = values u
  finite-float :: FiniteFloat F64 -> NotNaN F64
  finite-float x = x
  main :: Int
  main =
    let xs = (direct () :: List Bool) in
    let ys = (qualified () :: List (Option Bool)) in
    let zs = (aliased () :: List Bool) in
    case (xs, ys, zs) of
      (Cons False (Cons True Nil), Cons None (Cons (Some False) (Cons (Some True) Nil)), Cons False (Cons True Nil)) ->
        if feq-f64 (unrefine (finite-float 1.0)) 1.0 then 0 else 1
      _ -> 1
"#;
    let dir = common::project("finite_class_float_names", &[
        ("Data.Finite.cinch", include_str!("../prelude/Data/Finite.cinch")),
        ("Main.cinch", main),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

#[test]
fn dependent_float_literal_witnesses_preserve_rounding_and_bits() {
    let src = r#"
module Main where
  finite64 :: using (Finite x) => (x :: F64) -> F64
  finite64 x = x
  finite32 :: using (Finite x) => (x :: F32) -> F32
  finite32 x = x
  not-nan64 :: using (NotNaN x) => (x :: F64) -> F64
  not-nan64 x = x
  not-nan32 :: using (NotNaN x) => (x :: F32) -> F32
  not-nan32 x = x
  positive64 :: using (Positive x) => (x :: F64) -> F64
  positive64 x = x
  nonzero32 :: using (NonZero x) => (x :: F32) -> F32
  nonzero32 x = x
  nonnegative32 :: using (NonNegative x) => (x :: F32) -> F32
  nonnegative32 x = x
  unit64 :: using (0 <= x && x <= 1) => (x :: F64) -> F64
  unit64 x = x
  negative-unit32 :: using (-1 <= x && x <= 0) => (x :: F32) -> F32
  negative-unit32 x = x
  rounded32 :: using (16777216 <= x && x <= 16777216) => (x :: F32) -> F32
  rounded32 x = x
  finite-any :: forall a. using (Finite x) => (x :: a) -> a
  finite-any x = x
  main :: Int
  main =
    let fractional = feq-f64 (finite64 0.5) 0.5 && feq-f32 (finite32 (-0.25)) (-0.25) && feq-f64 (finite-any 0.125) 0.125 && feq-f32 (finite-any 0.125) 0.125 in
    let ranges = feq-f64 (unit64 0.5) 0.5 && feq-f32 (negative-unit32 (-0.25)) (-0.25) in
    let rounded = eq-u32 (f32-bits (rounded32 16777217.0)) 1266679808 in
    let zeros = eq-u64 (f64-bits (finite64 (-0.0))) 9223372036854775808 && eq-u32 (f32-bits (nonnegative32 (-1e-46))) 2147483648 in
    let subnormals = eq-u64 (f64-bits (positive64 5e-324)) 1 && eq-u32 (f32-bits (nonzero32 1e-45)) 1 in
    let infinity64 = f64-from-bits 9218868437227405312 in
    let infinity32 = f32-from-bits 2139095040 in
    let infinite64 = if fne-f64 infinity64 infinity64 then False else not (is-finite-f64 (not-nan64 infinity64)) in
    let infinite32 = if fne-f32 infinity32 infinity32 then False else not (is-finite-f32 (not-nan32 infinity32)) in
    if fractional && ranges && rounded && zeros && subnormals && infinite64 && infinite32 then 0 else 1
"#;
    assert_eq!(run_source(src).expect("run dependent IEEE literal witnesses"), 0);

    for (label, carrier, predicate, argument) in [
        ("negative fraction is not Positive", "F64", "Positive", "(-0.5)"),
        ("rounded F32 zero is not Positive", "F32", "Positive", "1e-46"),
        ("rounded F32 zero is not NonZero", "F32", "NonZero", "1e-46"),
        ("negative zero is not NonZero", "F64", "NonZero", "(-0.0)"),
        ("F32 overflow is not Finite", "F32", "Finite", "1e40"),
        ("F64 overflow is not Finite", "F64", "Finite", "1e400"),
        ("F32 NaN is not NotNaN", "F32", "NotNaN", "(f32-from-bits 2143289344)"),
        ("F64 NaN is not NotNaN", "F64", "NotNaN", "(f64-from-bits 9221120237041090561)"),
    ] {
        let source = format!(
            "module Main where\n  need :: using ({predicate} x) => (x :: {carrier}) -> {carrier}\n  need x = x\n  main :: Int\n  main = let value = need {argument} in 0\n"
        );
        assert!(check_sources(&source, "literal_negative.cinch").is_err(), "{label}");
    }
    let rounded_outside = r#"
module Main where
  need :: using (16777217 <= x) => (x :: F32) -> F32
  need x = x
  main :: Int
  main = let value = need 16777217.0 in 0
"#;
    assert!(check_sources(rounded_outside, "rounded_outside.cinch").is_err(),
        "F32 obligations must use rounded 16777216, not source decimal 16777217");
}
