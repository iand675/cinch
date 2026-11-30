//! Regression tests for multi-check niche `case` lowering combined with
//! `simplify::specialise_arguments` (unique-binder invariant).
//!
//! Routes through `common::build` / `common::source_frontend` so the exact same
//! tests verify both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use std::process::Command;

fn run_leak_free(tag: &str, source: &str, expected_exit: i32) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build(&dir, "Main.cinch", "prog")
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .output()
        .expect("run built binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    common::cleanup(&dir);
    assert_eq!(
        out.status.code(),
        Some(expected_exit),
        "{tag}: unexpected exit status; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("leaked=0"),
        "{tag}: memory leak detected; stderr:\n{stderr}"
    );
}

#[test]
fn niche_multi_check_ptr_specialize_no_dup_binders() {
    // Regression test for multi-check niche `case` lowering (`NicheCtorPlan::Ptr`
    // with `check_nonnull = true`, as in `Text.Http.MuxSegment` / `compare-paths-acc`).
    // Previously folding multiple checks with `mk_if(cond, then_e, acc.clone())`
    // duplicated every `let` and pattern binder inside the fallback arm `acc`,
    // violating Core's unique-binder invariant and panicking in `simplify::fresh_binder`
    // when `specialise_arguments` cloned the recursive function on a static `Rel` argument.
    let source = r#"module Main where
  data Seg where
    SegLit :: String -> Seg
    SegWild :: String -> Seg
    SegEnd :: Seg
    SegMulti :: String -> Seg

  data Rel where
    RelEq :: Rel
    RelMore :: Rel
    RelLess :: Rel
    RelDisjoint :: Rel

  combine :: Rel -> Rel -> Rel
  combine a b = case a of
    RelEq -> b
    RelDisjoint -> RelDisjoint
    RelMore -> case b of
      RelLess -> RelDisjoint
      RelDisjoint -> RelDisjoint
      _ -> RelMore
    RelLess -> case b of
      RelMore -> RelDisjoint
      RelDisjoint -> RelDisjoint
      _ -> RelLess

  cmp-seg :: Seg -> Seg -> Rel
  cmp-seg a b = case a of
    SegLit sa -> case b of
      SegLit sb -> if sa == sb then RelEq else RelDisjoint
      SegWild _ -> if sa == "" then RelDisjoint else RelMore
      SegEnd -> if sa == "" then RelEq else RelDisjoint
      SegMulti _ -> RelMore
    SegWild _ -> case b of
      SegWild _ -> RelEq
      SegLit sb -> if sb == "" then RelDisjoint else RelLess
      SegEnd -> RelDisjoint
      SegMulti _ -> RelMore
    SegEnd -> case b of
      SegEnd -> RelEq
      SegLit sb -> if sb == "" then RelEq else RelDisjoint
      SegWild _ -> RelDisjoint
      SegMulti _ -> RelMore
    SegMulti _ -> case b of
      SegMulti _ -> RelEq
      _ -> RelLess

  cmp-paths-acc :: List Seg -> List Seg -> Rel -> Rel
  cmp-paths-acc s1 s2 acc = case s1 of
    Nil -> case s2 of
      Nil -> acc
      Cons _ _ -> RelDisjoint
    Cons x xs -> case s2 of
      Nil -> RelDisjoint
      Cons y ys -> case x of
        SegMulti _ -> case y of
          SegMulti _ -> acc
          _ -> combine acc RelLess
        _ -> case y of
          SegMulti _ -> combine acc RelMore
          _ ->
            let step = cmp-seg x y in
            case step of
              RelDisjoint -> RelDisjoint
              _ -> cmp-paths-acc xs ys (combine acc step)

  rel-code :: Rel -> Int
  rel-code r = case r of
    RelEq -> 10
    RelMore -> 20
    RelLess -> 30
    RelDisjoint -> 40

  main :: Int
  main =
    let a = [SegLit "api", SegWild "id", SegEnd] in
    let b = [SegLit "api", SegLit "42", SegEnd] in
    let c = [SegLit "api", SegMulti "rest"] in
    let r1 = rel-code (cmp-paths-acc a b RelEq) in
    let r2 = rel-code (cmp-paths-acc b a RelEq) in
    let r3 = rel-code (cmp-paths-acc b c RelEq) in
    let r4 = rel-code (cmp-paths-acc a a RelEq) in
    -- r1=30 (Less), r2=20 (More), r3=20 (More), r4=10 (Eq) -> sum = 80
    if r1 + r2 + r3 + r4 == 80 then 42 else 1
"#;
    run_leak_free("niche_multi_check_ptr_spec", source, 42);
}

#[test]
fn poly_niche_multi_check_ptr_specialize_no_dup_binders() {
    // Polymorphic pointer-tagged niche sum (`PolyNicheCtor::Ptr` with `check_nonnull = true`)
    // exercising `specialize::rewrite_poly_niche` + `simplify::specialise_arguments`.
    let source = r#"module Main where
  data PolySeg a where
    PLit :: a -> PolySeg a
    PWild :: a -> PolySeg a
    PEnd :: PolySeg a
    PMulti :: a -> PolySeg a

  data Rel where
    RelEq :: Rel
    RelMore :: Rel
    RelLess :: Rel
    RelDisjoint :: Rel

  combine :: Rel -> Rel -> Rel
  combine a b = case a of
    RelEq -> b
    RelDisjoint -> RelDisjoint
    RelMore -> case b of
      RelLess -> RelDisjoint
      RelDisjoint -> RelDisjoint
      _ -> RelMore
    RelLess -> case b of
      RelMore -> RelDisjoint
      RelDisjoint -> RelDisjoint
      _ -> RelLess

  cmp-one :: PolySeg String -> PolySeg String -> Rel
  cmp-one a b = case a of
    PLit sa -> case b of
      PLit sb -> if sa == sb then RelEq else RelDisjoint
      PWild _ -> RelMore
      PEnd -> RelDisjoint
      PMulti _ -> RelMore
    PWild _ -> case b of
      PWild _ -> RelEq
      PLit _ -> RelLess
      PEnd -> RelDisjoint
      PMulti _ -> RelMore
    PEnd -> case b of
      PEnd -> RelEq
      _ -> RelDisjoint
    PMulti _ -> case b of
      PMulti _ -> RelEq
      _ -> RelLess

  cmp-acc :: List (PolySeg String) -> List (PolySeg String) -> Rel -> Rel
  cmp-acc s1 s2 acc = case s1 of
    Nil -> case s2 of
      Nil -> acc
      Cons _ _ -> RelDisjoint
    Cons x xs -> case s2 of
      Nil -> RelDisjoint
      Cons y ys -> case x of
        PMulti _ -> case y of
          PMulti _ -> acc
          _ -> combine acc RelLess
        _ -> case y of
          PMulti _ -> combine acc RelMore
          _ ->
            let step = cmp-one x y in
            case step of
              RelDisjoint -> RelDisjoint
              _ -> cmp-acc xs ys (combine acc step)

  rel-code :: Rel -> Int
  rel-code r = case r of
    RelEq -> 10
    RelMore -> 20
    RelLess -> 30
    RelDisjoint -> 40

  main :: Int
  main =
    let a = [PLit "api", PWild "id", PEnd] in
    let b = [PLit "api", PLit "42", PEnd] in
    let c = [PLit "api", PMulti "rest"] in
    let r1 = rel-code (cmp-acc a b RelEq) in
    let r2 = rel-code (cmp-acc b a RelEq) in
    let r3 = rel-code (cmp-acc b c RelEq) in
    let r4 = rel-code (cmp-acc a a RelEq) in
    if r1 + r2 + r3 + r4 == 80 then 42 else 1
"#;
    run_leak_free("poly_niche_multi_check_ptr_spec", source, 42);
}
