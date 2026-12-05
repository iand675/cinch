//! End-to-end integration tests for Perceus constructor reuse optimizations:
//! - Branch-sunk & nested-`Case`/`Let` reset/reuse (e.g. `Ordering` dispatch
//!   with an `EQ -> t` no-op arm)
//! - Same-constructor header (`-8`) and escaped-descriptor (`-16`) store elision
//! - Lean-style `partitionSelfSets` / `already_set` unchanged-field store elision
//! - Escaped-descriptor (>4 fields, shape 255) constructor reuse in Stage 3
//!
//! Routes through `common::build_executable` / `common::source_frontend` so the
//! same suite verifies both the Rust seed and Stage 3 self-hosted compilers.

mod common;

use cinch::core::TargetProfile;
use common::source_frontend;
use std::process::Command;

fn run_checked_with_stats(tag: &str, source: &str, expected_exit: i32) -> (u64, u64) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build_executable(&dir, "Main.cinch", "prog")
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .env("CINCH_ALLOC_STATS", "1")
        .output()
        .expect("run built binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(expected_exit),
        "{tag}: unexpected exit status; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("leaked=0"),
        "{tag}: memory leak detected; stderr:\n{stderr}"
    );
    let blocks = stderr
        .lines()
        .find(|l| l.starts_with("cinch-alloc:"))
        .and_then(|l| {
            l.split_whitespace()
                .find_map(|w| w.strip_prefix("header-blocks="))
                .and_then(|v| v.parse::<u64>().ok())
        })
        .unwrap_or(0);
    let freed = stderr
        .lines()
        .find(|l| l.starts_with("cinch-alloc:"))
        .and_then(|l| {
            l.split_whitespace()
                .find_map(|w| w.strip_prefix("freed="))
                .and_then(|v| v.parse::<u64>().ok())
        })
        .unwrap_or(0);
    common::cleanup(&dir);
    (blocks, freed)
}

fn collect_ir_fns(ir: &str, needle: &str) -> String {
    let matched: Vec<&str> = ir
        .split("\ndefine ")
        .filter(|d| {
            d.lines()
                .next()
                .is_some_and(|hdr| hdr.contains(needle) && hdr.contains('{'))
        })
        .collect();
    assert!(!matched.is_empty(), "expected IR function matching {needle:?}");
    matched.join("\ndefine ")
}

#[test]
fn tree_ordering_case_reuse_and_already_set_elide_allocs_and_stores() {
    let source = r#"
module Main where
  data Ordering where
    OLT :: Ordering
    OEQ :: Ordering
    OGT :: Ordering

  data Tree where
    Tip :: Tree
    Node :: I64 -> I64 -> Tree -> Tree -> Tree

  #[noinline]
  cmp-i64 :: I64 -> I64 -> Ordering
  cmp-i64 a b =
    if a < b then OLT
    else if a > b then OGT
    else OEQ

  #[noinline]
  insert :: I64 -> I64 -> Tree -> Tree
  insert k v t = case t of
    Tip -> Node k v Tip Tip
    Node kx vx l r -> case cmp-i64 k kx of
      OEQ -> if vx == v then t else Node kx v l r
      OLT -> Node kx vx (insert k v l) r
      OGT -> Node kx vx l (insert k v r)

  build :: I64 -> I64 -> Tree -> Tree
  build i n acc =
    if i >= n then acc
    else build (wrapping-add-i64 i 1) n (insert i i acc)

  update-hits :: I64 -> I64 -> Tree -> Tree
  update-hits i n acc =
    if i >= n then acc
    else
      let v = if i < 8 then wrapping-add-i64 i 1 else i in
      update-hits (wrapping-add-i64 i 1) n (insert i v acc)

  sum-tree :: Tree -> I64
  sum-tree t = case t of
    Tip -> 0
    Node k v l r -> wrapping-add-i64 (wrapping-add-i64 k v) (wrapping-add-i64 (sum-tree l) (sum-tree r))

  main :: Int
  main =
    let t0 = build 0 64 Tip in
    let t1 = update-hits 0 64 t0 in
    let total = sum-tree t1 in
    -- Sum_{i=0..63} 2*i = 63*64 = 4032; keys 0..7 add +1 => 4040.
    if total == 4040 then 42 else 1
"#;
    let (blocks, _) = run_checked_with_stats("tree_ordering_case_reuse", source, 42);
    // 64 unique Tip -> Node allocations plus tiny OLT/OGT/OEQ or startup overhead;
    // updating existing keys in place does NOT re-allocate 64*depth nodes (~2000).
    assert!(
        blocks < 160,
        "unique tree update-hits with sunk Ordering case must reuse nodes in-place, got {blocks} blocks"
    );

    let ir = source_frontend::emit_project_source_ir_profile(source, &TargetProfile::native())
        .expect("emit native IR");
    let insert_fn = collect_ir_fns(&ir, "Main.insert");
    assert!(
        insert_fn.contains("inttoptr i64"),
        "expected reuse path in Main.insert IR:\n{insert_fn}"
    );
}

#[test]
fn escaped_five_field_constructor_and_same_ctor_header_elision() {
    let source = r#"
module Main where
  data Quint where
    Quint :: I64 -> I64 -> I64 -> I64 -> I64 -> Quint

  #[noinline]
  bump-third :: Quint -> I64 -> Quint
  bump-third q delta = case q of
    Quint a b c d e -> Quint a b (wrapping-add-i64 c delta) d e

  step :: I64 -> Quint
  step n =
    if n <= 0 then Quint 1 2 0 4 5
    else bump-third (step (wrapping-sub-i64 n 1)) 3

  main :: Int
  main =
    let q1 = step 500 in
    case q1 of
      Quint a b c d e ->
        let ok = a == 1 && b == 2 && c == 1500 && d == 4 && e == 5 in
        if ok then 42 else 1
"#;
    let (blocks, _) = run_checked_with_stats("escaped_five_field_reuse", source, 42);
    assert!(
        blocks < 16,
        "500 unique Quint updates must reuse the single cell in-place, got {blocks} blocks"
    );

    let ir = source_frontend::emit_project_source_ir_profile(source, &TargetProfile::native())
        .expect("emit native IR");
    let bump_fn = collect_ir_fns(&ir, "Main.bump");
    assert!(
        bump_fn.contains("inttoptr i64"),
        "expected escaped 5-field reuse in Main.bump-third IR:\n{bump_fn}"
    );
    // Same-constructor + already_set elision stores ONLY the changed slot (offset 16
    // bytes in Rust seed, or GEP slot i64 2 in Stage 3) without re-writing header (-8/-16)
    // or unchanged slots (a, b, d, e).
    if let Some(after_hit) = bump_fn.split("\nreusehit").nth(1) {
        let hit_block = after_hit.split("\nreusemiss").next().unwrap_or(after_hit);
        let hit_stores = hit_block.matches("store i64").count();
        assert_eq!(
            hit_stores, 1,
            "expected exactly 1 changed-field store in reusehit block, got {hit_stores}:\n{hit_block}"
        );
        assert!(
            !hit_block.contains("i64 -1") && !hit_block.contains("i64 -2"),
            "expected same-ctor header/descriptor stores to be elided in reusehit block:\n{hit_block}"
        );
    } else {
        let rebuild_part = bump_fn
            .split("wrapping-add-i64")
            .nth(1)
            .unwrap_or(&bump_fn);
        let hit_part = rebuild_part
            .split("reusemiss")
            .next()
            .unwrap_or(rebuild_part);
        assert!(
            hit_part.contains("i64 16"),
            "expected store to changed field offset 16 in reuse hit path:\n{hit_part}"
        );
        for skipped_offset in ["i64 -8", "i64 -16", "i64 24", "i64 32"] {
            assert!(
                !hit_part.contains(skipped_offset),
                "expected {skipped_offset} store to be elided in same-ctor reuse hit path:\n{hit_part}"
            );
        }
    }
}
