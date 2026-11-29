//! Path-sensitive KnownBits + IntInterval abstract interpretation (PSSI)
//! across both the Rust seed simplifier and the Stage 3 self-hosted
//! compiler's online PE pass.
//!
//! All tests compile through `common::drive_opts` so they run identically
//! against both Stage 0 and `tooling/run_stage_targets.py --stage 3`.

mod common;
use cinch::driver::{DriverOptions, Mode};
use std::path::{Path, PathBuf};
use std::process::Command;

fn compile(tag: &str, source: &str, mode: Mode, opts: &DriverOptions) -> (PathBuf, PathBuf) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let out = dir.join(if matches!(mode, Mode::EmitIr) { "main.ll" } else { "main" });
    let code = common::drive_opts(mode, &dir, "Main.cinch", Some(out.clone()), opts)
        .unwrap_or_else(|e| panic!("{tag}: {e}"));
    assert_eq!(code, 0, "{tag}: compile");
    (dir, out)
}

fn ir(tag: &str, source: &str, opts: &DriverOptions) -> String {
    let (dir, out) = compile(tag, source, Mode::EmitIr, opts);
    let text = std::fs::read_to_string(&out).expect("read emitted IR");
    common::cleanup(&dir);
    text
}

fn run_checked(exe: &Path, tag: &str) {
    let out = Command::new(exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run built program");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(42), "{tag}: exit status; stderr:\n{stderr}");
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: leak check failed; stderr:\n{stderr}"
    );
}

#[test]
fn pssi_known_bits_and_intervals_prune_dead_branches_and_fold_masks() {
    let source = r#"module Main where
  import Data.Machine
  import Data.Int (int-from-i64)

  classify-byte :: U8 -> I64
  classify-byte b =
    let w = u8-to-u64 b in
    let w-masked = bit-and-u64 w 255 in
    if ge-u64 w-masked 256 then 19991111 else wrapping-u64-to-i64 w-masked

  aligned-tag :: U64 -> U64
  aligned-tag x =
    let shifted = wrapping-shl-u64 x 2 in
    let tagged = wrapping-add-u64 shifted 1 in
    let low = bit-and-u64 tagged 3 in
    if ne-u64 low 1 then 19992222 else 7

  bitmask-refine :: U64 -> U64
  bitmask-refine x =
    if eq-u64 (bit-and-u64 x 3) 2 then
      if ne-u64 (bit-and-u64 x 1) 0 then 19993333 else 9
    else 5

  signed-interval-prune :: I64 -> I64
  signed-interval-prune n =
    if ge-i64 n 0 then
      if lt-i64 n 0 then 19994444
      else if lt-i64 n 16 then
        if ge-i64 n 16 then 19995555 else 11
      else 13
    else 3

  reduced-product-range :: U64 -> U64
  reduced-product-range x =
    if ge-u64 x 4 then
      if lt-u64 x 8 then
        if eq-u64 (bit-and-u64 x 4) 4 then 15 else 19996666
      else 1
    else 2

  main :: Int
  main =
    let c1 = classify-byte 0 in
    let c2 = wrapping-u64-to-i64 (aligned-tag 123) in
    let c3 = wrapping-u64-to-i64 (bitmask-refine 6) in
    let c4 = signed-interval-prune 5 in
    let c5 = wrapping-u64-to-i64 (reduced-product-range 5) in
    int-from-i64 (wrapping-add-i64 c1 (wrapping-add-i64 c2 (wrapping-add-i64 c3 (wrapping-add-i64 c4 c5))))
"#;

    let opts = DriverOptions::default();
    let emitted = ir("pssi_ir", source, &opts);
    for dead_sentinel in ["19991111", "19992222", "19993333", "19994444", "19995555", "19996666"] {
        assert!(
            !emitted.contains(dead_sentinel),
            "expected dead branch sentinel {dead_sentinel} eliminated from emitted IR"
        );
    }

    let (dir, exe) = compile("pssi_run", source, Mode::Build, &opts);
    run_checked(&exe, "pssi_run");
    common::cleanup(&dir);
}

#[test]
fn pssi_soundness_preserves_wrapping_overflow_and_boundary_inputs() {
    let source = r#"module Main where
  import Data.Machine
  import Data.Int (int-from-i64)

  wrap-plus-one :: U64 -> U64
  wrap-plus-one x =
    let y = wrapping-add-u64 x 1 in
    if eq-u64 y 0 then 20 else 6

  popcnt-or-byte :: U8 -> U32
  popcnt-or-byte b =
    count-ones-u8 (bit-or-u8 b 255)

  main :: Int
  main =
    let a = wrapping-u64-to-i64 (wrap-plus-one 18446744073709551615) in
    let b = wrapping-u64-to-i64 (wrap-plus-one 5) in
    let c = wrapping-u64-to-i64 (u32-to-u64 (popcnt-or-byte 0)) in
    int-from-i64 (wrapping-add-i64 a (wrapping-add-i64 b (wrapping-add-i64 c 8)))
"#;

    let opts = DriverOptions::default();
    let emitted = ir("pssi_sound_ir", source, &opts);
    // `popcnt (b | 0xFF)` on U8 always equals 8 -> `u32-to-u64` -> `8`.
    // Meanwhile `wrap-plus-one` MUST NOT miscompile `x + 1 == 0` as unreachable!
    assert!(emitted.contains("@main") || emitted.contains("Main.main"));

    let (dir, exe) = compile("pssi_sound_run", source, Mode::Build, &opts);
    run_checked(&exe, "pssi_sound_run");
    common::cleanup(&dir);
}

#[test]
fn pssi_typeclass_instances_bits_eq_ord_prune_dead_branches() {
    let source = r#"module Main where
  import Data.Machine
  import Data.Int (int-from-i64)

  bits-i64-tag :: I64 -> I64
  bits-i64-tag x =
    let aligned = shift-left x 3 in
    let tagged = bit-or aligned 5 in
    if bit-and tagged 7 /= 5 then 19997777
    else if bit-and tagged 2 /= 0 then 19998888
    else 14

  bits-u64-interval :: U8 -> U64
  bits-u64-interval b =
    let w = u8-to-u64 b in
    let masked = bit-and w 255 in
    if masked >= 256 then 19999999
    else if bit-and masked 15 == 10 then
      if bit-and masked 3 /= 2 then 19996543 else 18
    else 10

  bits-u64-popcnt :: U8 -> U32
  bits-u64-popcnt b =
    let w = bit-or (u8-to-u64 b) 255 in
    let c = count-ones w in
    if c < 8 then 19995432 else 10

  main :: Int
  main =
    let a = bits-i64-tag 99 in
    let b = wrapping-u64-to-i64 (bits-u64-interval 10) in
    let c = wrapping-u64-to-i64 (u32-to-u64 (bits-u64-popcnt 7)) in
    int-from-i64 (wrapping-add-i64 a (wrapping-add-i64 b c))
"#;

    let opts = DriverOptions::default();
    let emitted = ir("pssi_tc_ir", source, &opts);
    for dead_sentinel in ["19997777", "19998888", "19999999", "19996543", "19995432"] {
        assert!(
            !emitted.contains(dead_sentinel),
            "expected dead branch sentinel {dead_sentinel} eliminated through Bits/Eq/Ord instances"
        );
    }

    let (dir, exe) = compile("pssi_tc_run", source, Mode::Build, &opts);
    run_checked(&exe, "pssi_tc_run");
    common::cleanup(&dir);
}
