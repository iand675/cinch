//! Regression tests for forward-referenced dependent calls (Bug 2) and
//! U128-returning direct/partial-application intrinsics (Bug 3).
mod common;

use cinch::driver::Mode;

#[test]
fn bug2_forward_ref_and_prior_dependent_nonzero_nat() {
    let dir = common::project(
        "bug2_fwd_dep",
        &[(
            "Main.cinch",
            r#"module Main where
  import Data.Nat

  sample-fwd :: Nat -> Nat -> Nat
  sample-fwd byte depth = nat-rem byte (pow2-fwd depth)

  pow2-fwd :: Nat -> NonZero Nat
  pow2-fwd n =
    if n == 0 then 1
    else if n == 1 then 2
    else if n == 2 then 4
    else if n == 3 then 8
    else if n == 4 then 16
    else 32

  pow2-prior :: Nat -> NonZero Nat
  pow2-prior n =
    if n == 0 then 1
    else if n == 1 then 2
    else if n == 2 then 4
    else if n == 3 then 8
    else if n == 4 then 16
    else 32

  sample-prior :: Nat -> Nat -> Nat
  sample-prior byte depth = nat-rem byte (pow2-prior depth)

  g :: Nat -> (d :: Nat) -> refined (r == d) Nat
  g _ d = d

  sample-ref :: Nat -> Nat
  sample-ref n = g 0 (f-fwd n)

  f-fwd :: Nat -> Nat
  f-fwd x = x

  main :: Int
  main = nat-to-int (sample-fwd 13 3 + sample-prior 29 4 + sample-ref 24)
"#,
        )],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 42);
    common::cleanup(&dir);
}

#[test]
fn bug3_bytes_load_u128_direct_and_partial_application() {
    let main_src = r#"module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Nat
  import Data.Wide

  read-u128-slice :: Bytes -> Nat -> U128
  read-u128-slice buf off =
    if off + 16 <= bytes-len buf then bytes-load-u128 buf off else (0 :: U128)

  main :: Int
  main =
    let buf = bytes-new 32 in
    let _ = bytes-set buf 16 42 in
    let _ = bytes-set buf 24 1 in
    let nl = bytes-len buf in
    if 16 <= nl then
      let direct = bytes-load-u128 buf (nl - 16) in
      let loader = read-u128-slice buf in
      let partial = loader (nl - 16) in
      let fnval = read-u128-slice in
      let via-val = fnval buf (nl - 16) in
      let add-u = wrapping-add-u128 direct (0 :: U128) in
      let xor-u = bit-xor-u128 partial (0 :: U128) in
      let expected = 18446744073709551658 in
      if nat-from-u128 direct == expected
        && direct == partial
        && direct == via-val
        && direct == add-u
        && direct == xor-u then 42 else 1
    else 2
"#;
    let direct_src = r#"module MainDirect where
  import Data.Bytes
  import Data.Nat
  import Data.Wide

  read-tail :: Bytes -> U128
  read-tail buf =
    let nl = bytes-len buf in
    if 16 <= nl then bytes-load-u128 buf (nl - 16) else (0 :: U128)

  main :: Int
  main =
    let buf = bytes-new 32 in
    let _ = bytes-set buf 16 42 in
    let w = read-tail buf in
    if nat-from-u128 w == 42 then 42 else 1
"#;
    let dir = common::project(
        "bug3_u128_app",
        &[("Main.cinch", main_src), ("MainDirect.cinch", direct_src)],
    );
    let ir_path = dir.join("main_direct.ll");
    common::drive(Mode::EmitIr, &dir, "MainDirect.cinch", Some(ir_path.clone()))
        .expect("emit IR for MainDirect.cinch");
    let ir = std::fs::read_to_string(&ir_path).expect("read emitted IR");
    assert!(
        !ir.contains("bytesLoadU128.app"),
        "direct bytes-load-u128 call must not emit bytesLoadU128.app closure"
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 42);
    common::cleanup(&dir);
}
