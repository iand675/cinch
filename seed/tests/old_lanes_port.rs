//! End-to-end verification of ported old-lane improvements:
//! - 64-byte SIMD byte-count accumulation (`data/bytes/search`, from `research-20261207-bytes`)
//! - Zero-division Neri-Schneider EAF calendar conversions (`data/time/date`, from `research-20261206-dragonbox`)
//! - Multiplicative Nat index lower-bound coverage refutation (`compiler/cinch/infer/imports.cinch`, from `research-20261208-elab-core`)
//!
//! Routed through `common::source_frontend` so every test runs on both the Rust
//! seed and the Stage 3 self-hosted compiler.

mod common;

use common::source_frontend::run_source;

fn expect_run(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

#[test]
fn simd_bulk_byte_count_crosses_64_byte_boundaries() {
    expect_run(
        "simd-bulk-byte-count",
        r#"
import data/bytes
import data/bytes/search
import data/machine
import data/nat

fill-const: (b: Bytes) -> Nat -> Nat -> U8 -> Bytes
fill-const b i n v =
  if i >= n then b
  else if i < bytes-len b then
    let _ = bytes-set-u8 b i v in
    fill-const b (i + 1) n v
  else b

fill-stride: (b: Bytes) -> Nat -> Nat -> Bytes
fill-stride b i n =
  if i >= n then b
  else if i < bytes-len b then
    let byte = wrapping-u64-to-u8 (bit-and-u64 (wrapping-add-u64 (wrapping-mul-u64 (nat-to-u64 i) 37) 11) 255) in
    let _ = bytes-set-u8 b i byte in
    fill-stride b (i + 1) n
  else b

nat-to-u64: Nat -> U64
nat-to-u64 n = case checked-nat-to-i64 n of
  Some i -> if 0 <= i then wrapping-i64-to-u64 i else 0
  None -> 0

expected-stride-hits: Nat -> Nat -> U64 -> U64
expected-stride-hits i n acc =
  if i >= n then acc
  else
    let v = bit-and-u64 (wrapping-add-u64 (wrapping-mul-u64 (nat-to-u64 i) 37) 11) 255 in
    let next = if eq-u64 v 128 then wrapping-add-u64 acc 1 else acc in
    expected-stride-hits (i + 1) n next

check-size: Nat -> Bool
check-size n =
  let
    all-ff = fill-const (bytes-new n) 0 n 255
    stride = fill-stride (bytes-new n) 0 n
    c-all = bytes-count-byte all-ff 255
    c-none = bytes-count-byte all-ff 254
    c-stride = bytes-count-byte stride 128
    exp-stride = expected-stride-hits 0 n 0
  in eq-u64 c-all (nat-to-u64 n)
    && eq-u64 c-none 0
    && eq-u64 c-stride exp-stride

main: Int
main =
  if check-size 63
    && check-size 64
    && check-size 65
    && check-size 79
    && check-size 80
    && check-size 81
    && check-size 127
    && check-size 128
    && check-size 129
    && check-size 255
    && check-size 256
    && check-size 257
    && check-size 1025
  then 0
  else 1
"#,
        0,
    );
}

#[test]
fn neri_schneider_eaf_calendar_round_trips() {
    expect_run(
        "neri-schneider-eaf",
        r#"
import data/option
import data/time/date

check-date: I64 -> I64 -> I64 -> I64 -> Bool
check-date y m d expected-epoch =
  case date y m d of
    None -> False
    Some dt ->
      let ep = to-epoch-days dt in
      if ep /= expected-epoch then False
      else case from-epoch-days ep of
        None -> False
        Some dt2 -> year dt2 == y && month dt2 == m && day dt2 == d

check-roundtrip-only: I64 -> I64 -> I64 -> Bool
check-roundtrip-only y m d =
  case date y m d of
    None -> False
    Some dt ->
      case from-epoch-days (to-epoch-days dt) of
        None -> False
        Some dt2 -> year dt2 == y && month dt2 == m && day dt2 == d

main: Int
main =
  if check-date 1970 1 1 0
    && check-date 1970 1 2 1
    && check-date 1969 12 31 (-1)
    && check-date 2000 2 29 11016
    && check-date 2000 3 1 11017
    && check-date 2024 2 29 19782
    && check-date 1900 2 28 (-25509)
    && check-date 1900 3 1 (-25508)
    && check-roundtrip-only 0 1 1
    && check-roundtrip-only 0 2 29
    && check-roundtrip-only (-1) 12 31
    && check-roundtrip-only (-9999) 1 1
    && check-roundtrip-only 9999 12 31
    && check-roundtrip-only 2026 12 15
  then 0
  else 1
"#,
        0,
    );
}

#[test]
fn multiplicative_nat_index_lower_bound_coverage() {
    expect_run(
        "multiplicative-nat-coverage",
        r#"
data Signal (channels: Nat)
  | Mono: Int -> Signal 1
  | Wide: forall (n: Nat). Int -> Signal ((n + 1) * 2)

observe: Signal 1 -> Int
observe signal = case signal of
  Mono x -> x

main: Int
main = if observe (Mono 42) == 42 then 0 else 1
"#,
        0,
    );
}
