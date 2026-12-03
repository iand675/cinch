//! Stage 0 + Stage 3 integration tests for O(1) clz `digits10`, 4-digit SWAR
//! decimal formatting (`Data.BytesBuilder`, `Data.String`, `Text.Show`), and
//! zero-copy SWAR 8-digit decimal parsing (`Text.Strconv`).
mod common;

fn run_program(tag: &str, main_src: &str) {
    let dir = common::project(
        tag,
        &[
            ("Data.Float.cinch", include_str!("../prelude/Data/Float.cinch")),
            (
                "Data.Unicode.Tables.cinch",
                include_str!("../prelude/Data/Unicode/Tables.cinch"),
            ),
            (
                "Data.Unicode.Kernel.cinch",
                include_str!("../prelude/Data/Unicode/Kernel.cinch"),
            ),
            (
                "Text.Strconv.cinch",
                include_str!("../prelude/Text/Strconv.cinch"),
            ),
            ("Main.cinch", main_src),
        ],
    );
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 0, "{tag}: failed with exit code {code}");
}

#[test]
fn digits10_pow10_and_pow2_boundaries_and_4digit_swar_formatting() {
    let src = r#"module Main where
  import Data.Bytes
  import Data.BytesBuilder
  import Data.Int
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Text.Show
  import Text.Strconv

  -- Reference O(digits) decimal string via plain Nat division by 10.
  ref-nat-digits :: Nat -> List Char -> List Char
  ref-nat-digits n acc =
    let d = nat-rem n 10 in
    let ch = case char-from-code (48 + d) of Some c -> c; None -> '0' in
    let q = nat-div n 10 in
    if q == 0 then Cons ch acc else ref-nat-digits q (Cons ch acc)

  ref-nat-str :: Nat -> String
  ref-nat-str n = pack (ref-nat-digits n Nil)

  u64-to-nat :: U64 -> Nat
  u64-to-nat w =
    let lo = u32-to-nat (wrapping-u64-to-u32 w) in
    let hi = u32-to-nat (wrapping-u64-to-u32 (wrapping-shr-u64 w 32)) in
    hi * 4294967296 + lo

  check-u64 :: U64 -> Bool
  check-u64 v =
    let expected = ref-nat-str (u64-to-nat v) in
    let s1 = string-from-u64 v in
    let s2 = sb-finish (sb-push-u64 (sb-new ()) v) in
    let s3 = case format-uint v 10 of Ok s -> s; Err _ -> "" in
    let dlen = u64-dec-len v in
    let elen = string-byte-length-i64 expected in
    let parsed = case parse-uint s1 10 64 of Ok u -> eq-u64 u v; Err _ -> False in
    let appended = (
      case append-uint (string-to-bytes "p=") v 10 of
        Ok bs ->
          case string-from-bytes bs of
            Some s -> s == string-concat "p=" expected
            None -> False
        Err _ -> False) in
    s1 == expected && s2 == expected && s3 == expected && eq-i64 dlen elen && parsed && appended

  check-around-pow10 :: Nat -> U64 -> Bool
  check-around-pow10 k p =
    let ok0 = check-u64 p in
    let ok1 = if gt-u64 p 0 then check-u64 (wrapping-sub-u64 p 1) else True in
    let ok2 = if lt-u64 p max-bound-u64 then check-u64 (wrapping-add-u64 p 1) else True in
    if not (ok0 && ok1 && ok2) then False
    else if k >= 19 then True
    else check-around-pow10 (k + 1) (wrapping-mul-u64 p 10)

  check-around-pow2 :: U32 -> Bool
  check-around-pow2 shift =
    if ge-u32 shift 64 then True
    else
      let p = wrapping-shl-u64 1 shift in
      let ok0 = check-u64 p in
      let ok1 = check-u64 (wrapping-sub-u64 p 1) in
      let ok2 = if lt-u64 p max-bound-u64 then check-u64 (wrapping-add-u64 p 1) else True in
      if ok0 && ok1 && ok2 then check-around-pow2 (wrapping-add-u32 shift 1)
      else False

  check-small-all :: U64 -> Bool
  check-small-all v =
    if gt-u64 v 1050 then True
    else if check-u64 v then check-small-all (wrapping-add-u64 v 1)
    else False

  check-i64 :: I64 -> String -> Bool
  check-i64 x expected =
    let s1 = string-from-i64 x in
    let s2 = sb-finish (sb-push-i64 (sb-new ()) x) in
    let s3 = itoa x in
    let s4 = int-to-string (int-from-i64 x) in
    let parsed = case atoi s1 of Ok v -> eq-i64 v x; Err _ -> False in
    let appended = (
      case append-int (string-to-bytes "x:") x 10 of
        Ok bs ->
          case string-from-bytes bs of
            Some s -> s == string-concat "x:" expected
            None -> False
        Err _ -> False) in
    s1 == expected && s2 == expected && s3 == expected && s4 == expected && parsed && appended

  check-hex :: U64 -> String -> Bool
  check-hex v expected =
    let s1 = string-from-hex-u64 v in
    let s2 = sb-finish (sb-push-hex-u64 (sb-new ()) v) in
    let s3 = case format-uint v 16 of Ok s -> s; Err _ -> "" in
    let parsed = case parse-uint s1 16 64 of Ok u -> eq-u64 u v; Err _ -> False in
    s1 == expected && s2 == expected && s3 == expected && parsed

  main :: Int
  main =
    if not (check-u64 0) then 1
    else if not (check-u64 max-bound-u64) then 2
    else if not (check-u64 (wrapping-sub-u64 max-bound-u64 1)) then 3
    else if not (check-around-pow10 0 1) then 4
    else if not (check-around-pow2 0) then 5
    else if not (check-small-all 0) then 6
    else if not (check-i64 0 "0") then 7
    else if not (check-i64 min-bound-i64 "-9223372036854775808") then 8
    else if not (check-i64 (wrapping-add-i64 min-bound-i64 1) "-9223372036854775807") then 9
    else if not (check-i64 max-bound-i64 "9223372036854775807") then 10
    else if not (check-i64 (wrapping-neg-i64 9999) "-9999") then 11
    else if not (check-i64 (wrapping-neg-i64 10000) "-10000") then 12
    else if not (check-hex 0 "0") then 13
    else if not (check-hex 15 "f") then 14
    else if not (check-hex 16 "10") then 15
    else if not (check-hex 16045690984503098046 "deadbeefcafebabe") then 16
    else if not (check-hex max-bound-u64 "ffffffffffffffff") then 17
    else 0
"#;
    run_program("int_swar_boundaries", src);
}

#[test]
fn show_bignum_and_padded_digits_contracts() {
    let src = r#"module Main where
  import Data.Bytes
  import Data.Int
  import Data.Nat
  import Data.Option
  import Data.String
  import Text.Show

  check-padded :: Nat -> Nat -> String -> Bool
  check-padded n k expected =
    let b = bytes-new k in
    let _ = nat-digits-into b 0 n k in
    case string-from-bytes b of
      Some s -> s == expected
      None -> False

  main :: Int
  main =
    let big1 = (9223372036854775808 :: Nat) in
    let big2 = (18446744073709551615 :: Nat) in
    let big3 = (18446744073709551616 :: Nat) in
    let p18 = (1000000000000000000 :: Nat) in
    let p36 = p18 * p18 in
    let big4 = p36 + 123456789012345678 in
    let big5 = saturating-sub p36 1 in
    let neg-big1 = int-neg (nat-to-int (9223372036854775809 :: Nat)) in
    let neg-big2 = int-neg (nat-to-int big4) in
    if nat-to-string 0 /= "0" then 1
    else if nat-to-string 9223372036854775807 /= "9223372036854775807" then 2
    else if nat-to-string big1 /= "9223372036854775808" then 3
    else if nat-to-string big2 /= "18446744073709551615" then 4
    else if nat-to-string big3 /= "18446744073709551616" then 5
    else if nat-to-string big4 /= "1000000000000000000123456789012345678" then 6
    else if nat-to-string big5 /= "999999999999999999999999999999999999" then 7
    else if nat-digit-count 0 /= 1 then 8
    else if nat-digit-count 9223372036854775807 /= 19 then 9
    else if nat-digit-count big1 /= 19 then 10
    else if nat-digit-count big2 /= 20 then 11
    else if nat-digit-count p36 /= 37 then 12
    else if nat-digit-count big5 /= 36 then 13
    else if int-to-string neg-big1 /= "-9223372036854775809" then 14
    else if int-to-string neg-big2 /= "-1000000000000000000123456789012345678" then 15
    else if not (check-padded 42 6 "000042") then 16
    else if not (check-padded 12345 10 "0000012345") then 17
    else if not (check-padded big4 40 "0001000000000000000000123456789012345678") then 18
    else 0
"#;
    run_program("int_swar_show_bignum", src);
}

#[test]
fn swar_eight_digit_parse_edge_cases_and_prng_roundtrip() {
    let src = r#"module Main where
  import Data.Bytes
  import Data.Int
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Text.Strconv

  -- Make an 8-byte string with byte `bad` placed at position `pos` (0..7) surrounded by '5'.
  make-bad-eight :: I64 -> U8 -> Option String
  make-bad-eight pos bad =
    let b = bytes-new 8 in
    let _ = bytes-set-u8-at b 0 53 in
    let _ = bytes-set-u8-at b 1 53 in
    let _ = bytes-set-u8-at b 2 53 in
    let _ = bytes-set-u8-at b 3 53 in
    let _ = bytes-set-u8-at b 4 53 in
    let _ = bytes-set-u8-at b 5 53 in
    let _ = bytes-set-u8-at b 6 53 in
    let _ = bytes-set-u8-at b 7 53 in
    let _ = if 0 <= pos && pos < bytes-len-i64 b then bytes-set-u8-at b pos bad else () in
    string-from-bytes b

  -- Every ASCII non-digit at any lane 0..7 must reject as StrconvSyntax.
  check-bad-lane :: I64 -> U8 -> Bool
  check-bad-lane pos bad =
    if ge-i64 pos 8 then True
    else
      case make-bad-eight pos bad of
        None -> True
        Some s ->
          case parse-uint s 10 64 of
            Err StrconvSyntax -> check-bad-lane (wrapping-add-i64 pos 1) bad
            _ -> False

  check-bad-bytes :: U8 -> Bool
  check-bad-bytes b =
    if ge-u8 b 128 then True
    else if ge-u8 b 48 && le-u8 b 57 then check-bad-bytes (wrapping-add-u8 b 1)
    else if check-bad-lane 0 b then check-bad-bytes (wrapping-add-u8 b 1)
    else False

  -- SplitMix64 generator for 4000 full-range round-trips across 1..20 digits.
  next-seed :: U64 -> U64
  next-seed s = wrapping-add-u64 s 11400714819323198485

  mix64 :: U64 -> U64
  mix64 z0 =
    let z1 = wrapping-mul-u64 (bit-xor-u64 z0 (wrapping-shr-u64 z0 30)) 13787848793156543929 in
    let z2 = wrapping-mul-u64 (bit-xor-u64 z1 (wrapping-shr-u64 z1 27)) 10723151780598845931 in
    bit-xor-u64 z2 (wrapping-shr-u64 z2 31)

  roundtrip-loop :: I64 -> U64 -> Bool
  roundtrip-loop rem seed =
    if le-i64 rem 0 then True
    else
      let s1 = next-seed seed in
      let raw = mix64 s1 in
      -- Vary bit width uniformly across 0..63 so every digit length 1..20 is heavily exercised.
      let shift = wrapping-u64-to-u32 (bit-and-u64 s1 63) in
      let u = wrapping-shr-u64 raw shift in
      let su = string-from-u64 u in
      let ok-u = case parse-uint su 10 64 of Ok v -> eq-u64 v u; Err _ -> False in
      let i = wrapping-u64-to-i64 raw in
      let si = itoa i in
      let ok-i = case atoi si of Ok v -> eq-i64 v i; Err _ -> False in
      if ok-u && ok-i then roundtrip-loop (wrapping-sub-i64 rem 1) s1
      else False

  main :: Int
  main =
    if not (check-bad-bytes 0) then 1
    else if not (roundtrip-loop 4000 123456789) then 2
    else case parse-uint "000000000000000012345678" 10 64 of
      Ok 12345678 ->
        (case parse-uint "12345678901234567890" 10 64 of
          Ok 12345678901234567890 ->
            (case parse-uint-with-clamp "9999999999999999" 10 32 of
              (4294967295, Some StrconvRange) ->
                (case parse-uint "12345678_90123456" 0 64 of
                  Ok 1234567890123456 ->
                    (case parse-uint "12345678_" 0 64 of
                      Err StrconvSyntax ->
                        (case parse-uint "12345678__9" 0 64 of
                          Err StrconvSyntax -> 0
                          _ -> 8)
                      _ -> 7)
                  _ -> 6)
              _ -> 5)
          _ -> 4)
      _ -> 3
"#;
    run_program("int_swar_parse_roundtrip", src);
}

#[test]
fn show_arbitrary_precision_decimal_in_fresh_sealed_strings() {
    // Includes both tagged and boxed values, both sides of the 64-bit
    // boundary, internal zero chunks, and the recursive conversion path.
    let wide = "12340000000000000007".repeat(200);
    let src = format!(
        r#"module Main where
  import Data.Bytes
  import Data.Int
  import Data.Nat
  import Data.String
  import Text.Show

  check-nat :: Nat -> String -> Bool
  check-nat value expected =
    let rendered = nat-to-string value in
    let copy = string-to-bytes rendered in
    if 0 < bytes-len copy then
      let _ = bytes-set copy 0 120 in
      bytes-get copy 0 == 120 && rendered == expected && nat-to-string value == expected
    else False

  check-int :: Int -> String -> Bool
  check-int value expected =
    int-to-string value == expected && int-to-string value == expected

  main :: Int
  main =
    if check-nat 0 "0" &&
      check-nat 9223372036854775807 "9223372036854775807" &&
      check-nat 9223372036854775808 "9223372036854775808" &&
      check-nat 18446744073709551615 "18446744073709551615" &&
      check-nat 18446744073709551616 "18446744073709551616" &&
      check-nat 100000000000000000000000000000000000009 "100000000000000000000000000000000000009" &&
      check-int (-9223372036854775808) "-9223372036854775808" &&
      check-int (-9223372036854775809) "-9223372036854775809" &&
      check-int 9223372036854775808 "9223372036854775808" &&
      check-nat {wide} "{wide}" &&
      check-int (-{wide}) "-{wide}"
    then 0 else 1
"#
    );
    run_program("wide_decimal_show", &src);
}
