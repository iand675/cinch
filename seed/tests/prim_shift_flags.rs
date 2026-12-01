mod common;

use cinch::prim_verify::llvm_ir::lower_llvm_fragment;
use cinch::prim_verify::sem::{eval_node, ConcreteVal, SemParam, SemTy};
use common::source_frontend;

// Following Fallin's checker-oracle approach, compare the modeled poison bit
// to an independent arithmetic oracle over the complete i8 input domain.
// https://cfallin.org/blog/2021/03/15/cranelift-isel-3/
#[test]
fn shift_poison_matches_wide_arithmetic_for_every_i8_pair() {
    let ty = SemTy::Bv(8);
    let params = ["value", "count"].map(|name| SemParam {
        index: usize::from(name == "count"),
        name: name.into(),
        ty,
        signed: false,
    });
    let byte = |bits: u8| ConcreteVal::Bv {
        width: 8,
        bits: bits.into(),
    };

    for op in [
        "shl",
        "shl nuw",
        "shl nsw",
        "shl nuw nsw",
        "lshr exact",
        "ashr exact",
    ] {
        let body = format!("%r = {op} i8 %0, %1\nret i8 %r\n");
        let program = lower_llvm_fragment(&body, &params, ty).unwrap();
        let (value, poison) = program.result.as_scalar().unwrap();
        for x in 0..=u8::MAX {
            for count in 0..=u8::MAX {
                let expected_poison = if count >= 8 {
                    true
                } else {
                    let factor = 1_i16 << count;
                    let unsigned_overflow = u8::try_from(i16::from(x) * factor).is_err();
                    let signed_overflow = i8::try_from(i16::from(x as i8) * factor).is_err();
                    (op.contains("nuw") && unsigned_overflow)
                        || (op.contains("nsw") && signed_overflow)
                        || (op.contains("exact") && i16::from(x) % factor != 0)
                };
                let args = [byte(x), byte(count)];
                assert_eq!(
                    eval_node(&program.graph, poison, &args).as_bool(),
                    expected_poison,
                    "{op}, value {x:#04x}, count {count}"
                );
                if !expected_poison {
                    let expected = if op.starts_with("shl") {
                        x << count
                    } else if op.starts_with("lshr") {
                        x >> count
                    } else {
                        ((x as i8) >> count) as u8
                    };
                    assert_eq!(eval_node(&program.graph, value, &args), byte(expected));
                }
            }
        }
    }
}

const ACCEPTED: &str = r#"
module Main where
  prim safe-shift :: U8 -> U8 where
    llvm {
      %x = and i8 %0, 63
      %l = shl nuw nsw i8 %x, 1
      %r = lshr exact i8 %l, 1
      ret i8 %r
    } justify verify
  main :: Int
  main = if safe-shift 255 == 63 then 0 else 1
"#;

#[test]
fn selected_frontend_checks_shift_flags_before_emitting_programs() {
    source_frontend::check_sources(ACCEPTED, "Main.cinch").expect("bounded round trip verifies");
    assert_eq!(
        source_frontend::run_source(ACCEPTED).expect("run verified shift"),
        0
    );

    for (op, ty, count) in [
        ("shl nuw", "i8", "1"),
        ("shl nsw", "i8", "1"),
        ("shl nuw nsw", "i8", "1"),
        ("lshr exact", "i8", "1"),
        ("ashr exact", "i8", "1"),
        ("shl", "i8", "8"),
    ] {
        let source = format!(
            r#"
module Main where
  prim check-shift :: U8 -> U8 where
    llvm {{
      %r = {op} {ty} %0, {count}
      ret i8 %r
    }} justify verify
  main :: Int
  main = 0
"#
        );
        let error = source_frontend::check_sources(&source, "Main.cinch")
            .expect_err(&format!("{op} with count {count} must fail verification"));
        assert!(
            error.contains("failed formal verification"),
            "{op}: {error}"
        );
    }
}

#[test]
fn selected_frontend_keeps_shift_poison_local_to_its_vector_lane() {
    for (op, bad, good) in [
        ("shl nuw", 128, 1),
        ("shl nsw", 64, 1),
        ("lshr exact", 1, 2),
    ] {
        let source = |lane| {
            format!(
                r#"
module Main where
  prim check-lane :: U8 -> U8 where
    llvm {{
      %first = insertelement <2 x i8> zeroinitializer, i8 {bad}, i32 0
      %values = insertelement <2 x i8> %first, i8 {good}, i32 1
      %count = insertelement <2 x i8> zeroinitializer, i8 1, i32 0
      %counts = insertelement <2 x i8> %count, i8 1, i32 1
      %r = {op} <2 x i8> %values, %counts
      %selected = extractelement <2 x i8> %r, i32 {lane}
      ret i8 %selected
    }} justify verify
  main :: Int
  main = 0
"#
            )
        };
        source_frontend::check_sources(&source(1), "Main.cinch").expect("clean lane verifies");
        let error = source_frontend::check_sources(&source(0), "Main.cinch")
            .expect_err("poisoned lane fails verification");
        assert!(
            error.contains("failed formal verification"),
            "{op}: {error}"
        );
    }
}
