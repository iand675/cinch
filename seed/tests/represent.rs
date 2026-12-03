//! Integration tests for ADT representational instances (`Represent t c`),
//! routed through `common::drive_with_profile` / `common::source_frontend` so
//! the exact same suite runs against both the Rust seed and the Stage 3
//! self-hosted compiler (`tooling/run_stage_targets.py --stage 3 represent`).

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use common::source_frontend::check_sources;
use std::path::PathBuf;
use std::process::Command;

/// Shared packed `BitList` (64 booleans per `U64` word = 8 booleans per byte)
/// with O(1) `empty`/`cons`/`uncons`/`length` and O(n/64) `index`, plus a
/// law signature supplying verified axioms for `justify`.
const BITLIST_DEFS: &str = r#"
  import Prim.Machine (bit-and-u64, bit-or-u64, wrapping-shl-u64, wrapping-shr-u64, eq-u64, ne-u64, eq-i64, lt-i64, wrapping-add-i64, wrapping-sub-i64)
  import Data.List (length, head, tail, take, reverse, map)

  -- Packed bit list: up to 64 booleans per U64 word (8 booleans per byte).
  data BitList where
    BEmpty :: BitList
    BChunk :: Int -> U64 -> I64 -> BitList -> BitList

  data BitStep where
    StepEmpty :: BitStep
    StepCons :: Bool -> BitList -> BitStep

  bit-list-empty :: BitList
  bit-list-empty = BEmpty

  bit-list-cons :: Bool -> BitList -> BitList
  bit-list-cons b xs =
    let bit = if b then (1 :: U64) else (0 :: U64) in
    case xs of
      BEmpty -> BChunk 1 bit 1 BEmpty
      BChunk n w k rest ->
        if lt-i64 k 64 then
          BChunk (n + 1) (bit-or-u64 (wrapping-shl-u64 w 1) bit) (wrapping-add-i64 k 1) rest
        else
          BChunk (n + 1) bit 1 xs

  bit-list-uncons :: BitList -> BitStep
  bit-list-uncons xs = case xs of
    BEmpty -> StepEmpty
    BChunk n w k rest ->
      let b = ne-u64 (bit-and-u64 w 1) 0 in
      let tl = if eq-i64 k 1 then rest else BChunk (n - 1) (wrapping-shr-u64 w 1) (wrapping-sub-i64 k 1) rest in
      StepCons b tl

  bit-list-length :: BitList -> Int
  bit-list-length xs = case xs of
    BEmpty -> 0
    BChunk n _ _ _ -> n

  bit-list-reconstruct :: BitList -> BitList
  bit-list-reconstruct xs = case bit-list-uncons xs of
    StepEmpty -> bit-list-empty
    StepCons b bs -> bit-list-cons b bs

  signature BitListLaws p where
    law empty-uncons :: Eq (bit-list-uncons bit-list-empty) StepEmpty
    law cons-uncons :: (b :: Bool) -> (bs :: BitList) -> Eq (bit-list-uncons (bit-list-cons b bs)) (StepCons b bs)
    law uncons-reconstruct :: (xs :: BitList) -> Eq (bit-list-reconstruct xs) xs
    law length-hom :: using (r :: Represent (List Bool) BitList) => (xs :: BitList) -> Eq (List.length (represent-from xs)) (bit-list-length xs)
"#;

fn make_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch-repr-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp project dir");
    for (fname, content) in files {
        std::fs::write(dir.join(fname), content).expect("write source file");
    }
    dir
}

fn build_and_run(name: &str, files: &[(&str, &str)], leak_check: bool) -> i32 {
    let dir = make_project(name, files);
    let exe = common::build_executable(&dir, "Main.cinch", "app")
        .unwrap_or_else(|e| panic!("{name}: build failed:\n{e}"));
    let mut cmd = Command::new(&exe);
    if leak_check {
        cmd.env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1");
    }
    let out = cmd.output().unwrap_or_else(|e| panic!("{name}: run failed: {e}"));
    if leak_check {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("leaked=0") && !stderr.contains("ERROR"),
            "{name}: leak check reported issues:\n{stderr}"
        );
    }
    out.status.code().unwrap_or(-1)
}

fn expect_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, name) {
        Ok(_) => panic!("{name}: expected error containing {needle:?}, but program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

#[test]
fn implicit_bitlist_tier1_tier2_and_specialize() {
    let src = format!(
        r#"module Main where
{BITLIST_DEFS}
  implicit instance Bits :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs
    specialize length = bit-list-length justify BitListLaws.length-hom

  build-alternating :: Int -> List Bool
  build-alternating n =
    if n <= 0 then Nil
    else Cons (if n == (n / 2) * 2 then True else False) (build-alternating (n - 1))

  count-true :: List Bool -> Int
  count-true xs = case xs of
    Nil -> 0
    Cons b bs -> (if b then 1 else 0) + count-true bs

  bool-to-int :: Bool -> Int
  bool-to-int b = if b then 1 else 0

  sum-ints :: List Int -> Int
  sum-ints xs = case xs of
    Nil -> 0
    Cons x xs' -> x + sum-ints xs'

  opt-bool-to-int :: Option Bool -> Int
  opt-bool-to-int o = case o of
    None -> 0
    Some b -> if b then 1 else 0

  poly-head :: forall a. List a -> Option a
  poly-head xs = case xs of
    Nil -> None
    Cons x _ -> Some x

  poly-take :: forall a. Int -> List a -> List a
  poly-take n xs =
    if n <= 0 then Nil
    else case xs of
      Nil -> Nil
      Cons x rest -> Cons x (poly-take (n - 1) rest)

  poly-rev-go :: forall a. List a -> List a -> List a
  poly-rev-go acc xs = case xs of
    Nil -> acc
    Cons x rest -> poly-rev-go (Cons x acc) rest

  poly-reverse :: forall a. List a -> List a
  poly-reverse xs = poly-rev-go Nil xs

  poly-map :: forall a b. (a -> b) -> List a -> List b
  poly-map f xs = case xs of
    Nil -> Nil
    Cons x rest -> Cons (f x) (poly-map f rest)

  main :: Int
  main =
    -- 130 booleans spans 3 packed U64 chunks (64 + 64 + 2)
    let xs = build-alternating 130 in
    let len = length xs in
    let trues = count-true xs in
    let first-ok = opt-bool-to-int (poly-head xs) in
    let taken = poly-take 5 xs in
    let taken-len = length taken in
    let rev-first = opt-bool-to-int (poly-head (poly-reverse taken)) in
    let mapped-sum = sum-ints (poly-map bool-to-int taken) in
    -- len=130, trues=65, first-ok=1 (130 is even -> True), taken-len=5, rev-first=1 (126 is even -> True), mapped-sum=3
    -- Total: 130 + 65 + 1 + 5 + 1 + 3 = 205 (fits in exit code 0..255!)
    len + trues + first-ok + taken-len + rev-first + mapped-sum
"#
    );

    let code = build_and_run("bitlist_tier1_tier2", &[("Main.cinch", &src)], true);
    assert_eq!(code, 205);
}

#[test]
fn manifest_records_declared_assumptions_and_specialize_sites() {
    let src = format!(
        r#"module Main where
{BITLIST_DEFS}
  implicit instance Bits :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs
    specialize length = bit-list-length justify BitListLaws.length-hom

  main :: Int
  main = length (Cons True (Cons False Nil))
"#
    );

    let dir = make_project("bitlist_manifest", &[("Main.cinch", &src)]);
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("check succeeded");
    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("manifest exists");
    assert!(
        manifest.contains("Main.empty-uncons")
            && manifest.contains("Main.cons-uncons")
            && manifest.contains("Main.uncons-reconstruct")
            && manifest.contains("Main.length-hom"),
        "manifest must record cited Represent laws in assumptions.declared:\n{manifest}"
    );
    assert!(
        manifest.contains("represent:Main.Bits.Data.List.length"),
        "manifest must record fired Represent specialize sites:\n{manifest}"
    );
}

#[test]
fn tier3_opaque_rank2_lazy_one_step_view_proxy_and_unwrap() {
    let src = format!(
        r#"module Main where
{BITLIST_DEFS}
  implicit instance Bits :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs
    specialize length = bit-list-length justify BitListLaws.length-hom

  -- Opaque Rank-2 function: cannot be monomorphized at call site, so the
  -- compiler crosses the boundary with an O(1) lazy 1-step view proxy!
  apply-poly-head :: (forall a. List a -> Option a) -> List Bool -> Int
  apply-poly-head f xs = case f xs of
    None -> 0
    Some b -> if b then 11 else 22

  -- Opaque Rank-2 identity: exercises outgoing proxy + incoming O(1) proxy unwrap!
  apply-poly-id :: (forall a. List a -> List a) -> List Bool -> List Bool
  apply-poly-id f xs = f xs

  poly-head :: forall a. List a -> Option a
  poly-head xs = case xs of
    Nil -> None
    Cons x _ -> Some x

  poly-id :: forall a. List a -> List a
  poly-id xs = xs

  poly-second :: forall a. List a -> Option a
  poly-second xs = case xs of
    Nil -> None
    Cons _ tl -> case tl of
      Nil -> None
      Cons y _ -> Some y

  build-n :: Int -> List Bool
  build-n n =
    if n <= 0 then Nil
    else Cons (if n == 200 then True else False) (build-n (n - 1))

  main :: Int
  main =
    let xs = build-n 200 in
    let h = apply-poly-head poly-head xs in
    let s = apply-poly-head poly-second xs in
    let ys = apply-poly-id poly-id xs in
    let n = length ys in
    -- h = 11 (head is True), s = 22 (second is False), n = 200 -> 11 + 22 + 200 = 233
    h + s + n
"#
    );

    let code = build_and_run("tier3_lazy_proxy", &[("Main.cinch", &src)], true);
    assert_eq!(code, 233);
}

#[test]
fn named_via_and_with_repr_scoping() {
    let src = format!(
        r#"module Main where
{BITLIST_DEFS}
  instance Dense :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs
    specialize length = bit-list-length justify BitListLaws.length-hom

  make-dense :: List Bool via Dense
  make-dense = with (List Bool via Dense) in Cons True (Cons False (Cons True Nil))

  dense-len :: List Bool via Dense -> Int
  dense-len xs = with (List Bool via Dense) in length xs

  main :: Int
  main = dense-len make-dense
"#
    );

    let code = build_and_run("named_via_with", &[("Main.cinch", &src)], true);
    assert_eq!(code, 3);
}

#[test]
fn non_recursive_raw_carrier_with_justify_refl() {
    let src = r#"module Main where
  import Prim.Machine (bit-and-u8, bit-or-u8, eq-u8, ne-u8)

  data BoolPair where
    BP :: Bool -> Bool -> BoolPair

  data PairStep where
    PS :: Bool -> Bool -> PairStep

  pack-pair :: Bool -> Bool -> U8
  pack-pair a b =
    bit-or-u8 (if a then (1 :: U8) else (0 :: U8)) (if b then (2 :: U8) else (0 :: U8))

  unpack-pair :: U8 -> PairStep
  unpack-pair w = PS (ne-u8 (bit-and-u8 w 1) 0) (ne-u8 (bit-and-u8 w 2) 0)

  repack-pair :: U8 -> U8
  repack-pair w = case unpack-pair w of
    PS a b -> pack-pair a b

  signature PairLaws p where
    law bp-sec :: (a :: Bool) -> (b :: Bool) -> Eq (unpack-pair (pack-pair a b)) (PS a b)
    law bp-ret :: (w :: U8) -> Eq (repack-pair w) w

  implicit instance PackedPair :: Represent BoolPair U8 where
    BP a b = pack-pair a b
    view w = case unpack-pair w of
      PS a b -> BP a b
    justify BP a b = PairLaws.bp-sec a b
    justify view w = PairLaws.bp-ret w

  score :: BoolPair -> Int
  score p = case p of
    BP a b -> (if a then 10 else 0) + (if b then 3 else 0)

  main :: Int
  main = score (BP True True) + score (BP True False) + score (BP False True)
"#;

    let code = build_and_run("raw_carrier_boolpair", &[("Main.cinch", src)], true);
    // 13 + 10 + 3 = 26
    assert_eq!(code, 26);
}

#[test]
fn mandatory_justify_and_coherence_rejections() {
    // 1. Missing justify on constructor
    let missing_ctor_justify = format!(
        r#"module Main where
{BITLIST_DEFS}
  implicit instance Bits :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs
  main :: Int
  main = 0
"#
    );
    expect_err("missing_ctor_justify.cinch", &missing_ctor_justify, "missing mandatory `justify Nil`");

    // 2. Missing justify on view
    let missing_view_justify = format!(
        r#"module Main where
{BITLIST_DEFS}
  implicit instance Bits :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
  main :: Int
  main = 0
"#
    );
    expect_err("missing_view_justify.cinch", &missing_view_justify, "missing mandatory `justify view`");

    // 3. Missing justify on specialize
    let missing_spec_justify = format!(
        r#"module Main where
{BITLIST_DEFS}
  implicit instance Bits :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs
    specialize length = bit-list-length
  main :: Int
  main = 0
"#
    );
    expect_err("missing_spec_justify.cinch", &missing_spec_justify, "requires a `justify` clause");

    // 4. Overlapping implicit Represent instances
    let overlapping = format!(
        r#"module Main where
{BITLIST_DEFS}
  implicit instance BitsA :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs

  implicit instance BitsB :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs

  main :: Int
  main = 0
"#
    );
    expect_err("overlapping_implicit.cinch", &overlapping, "overlapping implicit `Represent`");

    // 5. Representation mismatch between distinct named instances
    let mismatch = format!(
        r#"module Main where
{BITLIST_DEFS}
  instance DenseA :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs

  instance DenseB :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs

  take-b :: List Bool via DenseB -> Int
  take-b xs = with (List Bool via DenseB) in length xs

  make-a :: List Bool via DenseA
  make-a = with (List Bool via DenseA) in Nil

  main :: Int
  main = take-b make-a
"#
    );
    expect_err("repr_mismatch.cinch", &mismatch, "representation mismatch");
}

#[test]
fn cross_module_represent_implicit_and_named() {
    let bits_mod = format!(
        r#"module Bits where
{BITLIST_DEFS}
  export BitList, BitStep, StepEmpty, StepCons, bit-list-empty, bit-list-cons, bit-list-uncons, bit-list-length

  implicit instance Bits :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs
    specialize length = bit-list-length justify BitListLaws.length-hom
"#
    );
    let main_mod = r#"module Main where
  import Bits

  apply-poly-head :: (forall a. List a -> Option a) -> List Bool -> Int
  apply-poly-head f xs = case f xs of
    None -> 0
    Some b -> if b then 10 else 20

  poly-head :: forall a. List a -> Option a
  poly-head xs = case xs of
    Nil -> None
    Cons x _ -> Some x

  poly-take :: forall a. Int -> List a -> List a
  poly-take n xs =
    if n <= 0 then Nil
    else case xs of
      Nil -> Nil
      Cons x rest -> Cons x (poly-take (n - 1) rest)

  build-n :: Int -> List Bool
  build-n n =
    if n <= 0 then Nil
    else Cons (if n == 100 then True else False) (build-n (n - 1))

  main :: Int
  main =
    let xs = build-n 100 in
    let n = length xs in
    let h = apply-poly-head poly-head xs in
    let t = length (poly-take 7 xs) in
    -- 100 + 10 + 7 = 117
    n + h + t
"#;
    let code = build_and_run(
        "cross_module_repr",
        &[("Bits.cinch", &bits_mod), ("Main.cinch", main_mod)],
        true,
    );
    assert_eq!(code, 117);
}

#[test]
fn ir_verifies_packed_lowering_and_lazy_proxy_gating() {
    let tier12_src = format!(
        r#"module Main where
{BITLIST_DEFS}
  implicit instance Bits :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs
    specialize length = bit-list-length justify BitListLaws.length-hom

  main :: Int
  main =
    let xs = Cons True (Cons False Nil) in
    length xs
"#
    );
    let plain_ir = common::source_frontend::emit_ir(
        "module Main where\n  main :: Int\n  main = length (Cons True (Cons False Nil))\n",
    )
    .expect("emit_ir plain");
    assert!(
        !plain_ir.contains("cinch.view.force"),
        "programs without Represent must not emit @cinch.view.force"
    );

    let ir12 = common::source_frontend::emit_ir(&tier12_src).expect("emit_ir tier12");
    assert!(
        ir12.contains("bit-list-length")
            || ir12.contains("bit$2dlist$2dlength")
            || ir12.contains("Bits$ctor_Cons")
            || ir12.contains("Bits_repr_ctor_Cons"),
        "Tier-1/2 IR should lower List Bool through BitList builders/fast-paths"
    );
    let main_header = ir12
        .find("define i64 @\"Main.main\"")
        .or_else(|| ir12.find("define i64 @\"cinch.typed.m.Main.main\""))
        .or_else(|| ir12.find("define i64 @\"m.Main.main\""));
    if let Some(main_start) = main_header {
        let main_end = ir12[main_start..].find("\n}\n").map(|n| main_start + n).unwrap_or(ir12.len());
        let main_ir = &ir12[main_start..main_end];
        assert!(
            !main_ir.contains("Data.Core.Cons")
                && !main_ir.contains("Data$2eCore$2eCons")
                && !main_ir.contains("cinch.view.force"),
            "Tier-1/2 Main.main should allocate zero List.Cons nodes and never force a proxy:\n{main_ir}"
        );
    }

    let tier3_src = format!(
        r#"module Main where
{BITLIST_DEFS}
  implicit instance Bits :: Represent (List Bool) BitList where
    Nil = bit-list-empty
    Cons b bs = bit-list-cons b bs
    view xs = case bit-list-uncons xs of
      StepEmpty -> Nil
      StepCons b bs -> Cons b bs
    justify Nil = BitListLaws.empty-uncons
    justify Cons b bs = BitListLaws.cons-uncons b bs
    justify view xs = BitListLaws.uncons-reconstruct xs
    specialize length = bit-list-length justify BitListLaws.length-hom

  apply-poly-head :: (forall a. List a -> Option a) -> List Bool -> Int
  apply-poly-head f xs = case f xs of
    None -> 0
    Some b -> if b then 1 else 2

  poly-head :: forall a. List a -> Option a
  poly-head xs = case xs of
    Nil -> None
    Cons x _ -> Some x

  main :: Int
  main = apply-poly-head poly-head (Cons True Nil)
"#
    );
    let ir3 = common::source_frontend::emit_ir(&tier3_src).expect("emit_ir tier3");
    assert!(
        ir3.contains("cinch.view.force"),
        "Tier-3 Rank-2 boundary must emit @cinch.view.force for O(1) lazy 1-step view proxies"
    );
}

