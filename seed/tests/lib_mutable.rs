//! The mutable containers (`Data.Mutable.*`): the behaviour program
//! `fixtures/mutable_containers.cinch`, compiled and run through the
//! driver the CLI uses, plus the source-level properties the trusted core
//! rests on.
//!
//! The program's exit code is its verdict: 0 when every check passed,
//! otherwise the number of the first check that failed, in `CHECKS`
//! order. The checks cover growth and indexing (`Vec`, `Deque`), the
//! middle operations and the introsort (random, sorted, reversed and
//! constant inputs, and a `String` comparator), freezing and thawing
//! against `Data.Array`, iteration whose action mutates the container,
//! the hash table at 50,000 keys, delete churn (twenty rounds of 5,000
//! inserts and deletes must leave the capacity where it was: the F14
//! overflow counts make deletion tombstone-free), 300 keys sharing one
//! digest, `String` keys through the whole update family, the set, the
//! ring wrapping while it grows, the 4-ary heap (min, max and Floyd
//! build), the fixed array and the cell, the B-tree against a model over
//! 40,000 random inserts and deletes (with `btree-verify` checking its
//! whole structure every 2,000 steps, then floor, ceiling, range folds and
//! a draining pop-min), the ordered set, the bitset, union-find, the
//! insertion-ordered map against a model of its order under random swap-
//! and shift-removes, and the LRU cache against a list model of recency
//! and eviction.
//!
//! A container bug that reads an empty slot is not a wrong answer here but
//! a trap (`cinch_slots_fault`, exit 71), so the leak line and the exit
//! code together say the program both computed the right answers and kept
//! every reference count balanced.

mod common;

const MAIN: &str = include_str!("fixtures/mutable_containers.cinch");

/// The modules a client copies beside its entry file (the non-embedded
/// source closure: `Data.Mutable.*` and `Data.Array`).
const MODULES: &[(&str, &str)] = &[
    ("Data.Mutable.Vec.cinch", include_str!("../prelude/data/mutable/vec.cinch")),
    ("Data.Mutable.HashTable.cinch", include_str!("../prelude/data/mutable/hash-table.cinch")),
    ("Data.Mutable.HashSet.cinch", include_str!("../prelude/data/mutable/hash-set.cinch")),
    ("Data.Mutable.Deque.cinch", include_str!("../prelude/data/mutable/deque.cinch")),
    ("Data.Mutable.Heap.cinch", include_str!("../prelude/data/mutable/heap.cinch")),
    ("Data.Mutable.Array.cinch", include_str!("../prelude/data/mutable/array.cinch")),
    ("Data.Mutable.Var.cinch", include_str!("../prelude/data/mutable/var.cinch")),
    ("Data.Mutable.BTree.cinch", include_str!("../prelude/data/mutable/btree.cinch")),
    ("Data.Mutable.BTreeSet.cinch", include_str!("../prelude/data/mutable/btree-set.cinch")),
    ("Data.Mutable.BitSet.cinch", include_str!("../prelude/data/mutable/bit-set.cinch")),
    ("Data.Mutable.UnionFind.cinch", include_str!("../prelude/data/mutable/union-find.cinch")),
    ("Data.Mutable.IndexMap.cinch", include_str!("../prelude/data/mutable/index-map.cinch")),
    ("Data.Mutable.LruCache.cinch", include_str!("../prelude/data/mutable/lru-cache.cinch")),
    ("Data.Mutable.cinch", include_str!("../prelude/data/mutable.cinch")),
    ("Data.Array.cinch", include_str!("../prelude/data/array.cinch")),
];

/// The checks, in the order `main` runs them (exit code k names check k).
const CHECKS: &[&str] = &[
    "vec-basics",
    "vec-middle",
    "vec-sort",
    "vec-views",
    "table-scale",
    "table-delete-churn",
    "table-collisions",
    "table-updates",
    "set",
    "deque",
    "heap",
    "array-var",
    "btree-against-a-model",
    "btree-set",
    "bitset",
    "union-find",
    "index-map-against-a-model",
    "lru-cache-against-a-model",
];

fn project(tag: &str, main: &str) -> std::path::PathBuf {
    let mut files: Vec<(&str, &str)> = MODULES.to_vec();
    files.push(("Main.cinch", main));
    common::project(tag, &files)
}

#[test]
fn every_container_check_passes() {
    let dir = project("mutable_behaviour", MAIN);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(
        code,
        0,
        "the mutable containers' first failed check is {}",
        usize::try_from(code)
            .ok()
            .and_then(|k| k.checked_sub(1))
            .and_then(|k| CHECKS.get(k))
            .copied()
            .unwrap_or("not a check number (a trap or a crash)")
    );
}

#[test]
fn a_later_use_fixes_one_monomorphic_hash_key() {
    let source = r#"module Main where
  import Data.Mutable.HashTable
  main :: Unit ->{Mut r} Int
  main u =
    let t = hash-table-new () in
    let before = hash-table-member t 3 in
    let put = hash-table-insert t (3 :: Nat) True in
    if before then 1 else if hash-table-member t (3 :: Nat) then 0 else 2
"#;
    let dir = project("mutable_inferred_hash_key", source);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);

    let mixed = source.replace("else if hash-table-member t (3 :: Nat)", "else if hash-table-member t True");
    let dir = project("mutable_conflicting_hash_keys", &mixed);
    let error = common::check(&dir, "Main.cinch").expect_err("all uses share one hash-key type");
    common::cleanup(&dir);
    assert!(error.contains("Nat") && error.contains("Bool"), "{error}");
}

#[test]
fn the_facade_reexports_every_container() {
    // One import, `Data.Mutable`, reaches every container's vocabulary.
    let main = r#"
module Main where

  import Data.Option
  import Data.Mutable

  main :: Unit ->{Mut r} Int
  main u =
    let v = vec-from-list (Cons (3 :: Nat) (Cons 1 (Cons 2 Nil))) in
    let s = vec-sort v in
    let t = hash-table-new () in
    let i = hash-table-insert t "k" (1 :: Nat) in
    let q = deque-new () in
    let p = deque-push-front q (5 :: Nat) in
    let h = heap-from-list (Cons (4 :: Nat) (Cons 2 Nil)) in
    let c = var-new (0 :: Nat) in
    let w = var-write c 9 in
    let a = mut-array-new 2 (7 :: Nat) in
    let hs = hash-set-from-list (Cons (1 :: Nat) (Cons 1 Nil)) in
    let bt = btree-from-list (Cons ((2 :: Nat), "b") (Cons (1, "a") Nil)) in
    let im = index-map-from-list (Cons ("z", (1 :: Nat)) Nil) in
    let lru = lru-new 4 in
    let put = lru-put lru (1 :: Nat) (2 :: Nat) in
    let bits = bitset-from-list (Cons 3 Nil) in
    let uf = union-find-new 3 in
    let bs = btree-set-from-list (Cons (5 :: Nat) Nil) in
    if btree-size bt == 2 && index-map-size im == 1 && lru-size lru == 1 && bitset-count bits == 1
       && union-find-set-count uf == 3 && btree-set-size bs == 1 && vec-length v == 3 && hash-table-size t == 1 && deque-length q == 1 && heap-length h == 2
       && var-read c == 9 && mut-array-length a == 2 && hash-set-size hs == 1 then 0 else 1
"#;
    let dir = project("mutable_facade", main);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 0);
}

#[test]
fn a_pure_function_cannot_touch_a_container() {
    // The `Mut r` row is the capability: a definition without it in its
    // row cannot call a container operation, so purity is kept by the
    // checker, not by convention.
    let main = r#"
module Main where

  import Data.Mutable.Vec

  sneaky :: U64 -> U64
  sneaky n =
    let v = vec-new () in
    let p = vec-push v n in
    vec-length v

  main :: Unit ->{Mut r} Int
  main u = if sneaky 3 == 1 then 0 else 1
"#;
    let dir = project("mutable_purity", main);
    let checked = common::check(&dir, "Main.cinch");
    common::cleanup(&dir);
    let err = checked.expect_err("a pure definition calling a container operation must be refused");
    assert!(err.contains("effect rows do not match"), "{err}");
}

#[test]
fn the_trusted_core_never_leaves_its_modules() {
    // Every module declares the `cinch.runtime.slots*` intrinsics it uses
    // privately; none may appear in an export list, since a read of an
    // unwritten slot is only sound behind a container's own invariant.
    for (name, source) in MODULES.iter().filter(|(n, _)| n.starts_with("Data.Mutable.")) {
        let imported: Vec<&str> = source
            .lines()
            .filter_map(|l| l.trim().strip_prefix("foreign import ccall \"cinch.runtime.slots"))
            .filter_map(|rest| rest.split('"').nth(1))
            .filter_map(|rest| rest.split_whitespace().next())
            .collect();
        for line in source.lines().map(str::trim).filter(|l| l.starts_with("export ")) {
            for word in line.trim_start_matches("export ").split(',').map(str::trim) {
                assert!(!imported.contains(&word), "{name} exports its trusted intrinsic {word}");
            }
        }
    }
}

fn assert_mutable_exhausts_heap(tag: &str, main: &str) {
    let dir = project(tag, main);
    let exe = common::build_executable(&dir, "Main.cinch", "mut-oversized")
        .unwrap_or_else(|e| panic!("{tag}: {e}"));
    let out = std::process::Command::new(&exe)
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run oversized mutable capacity probe");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(73),
        "{tag}: expected exit 73 (exhausted: heap), got {:?}; stderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("exhausted: heap"),
        "{tag}: expected 'exhausted: heap' in stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains("corrupt"),
        "{tag}: unexpected corrupt panic in stderr:\n{stderr}"
    );
    common::cleanup(&dir);
}

#[test]
fn oversized_mutable_capacities_exhaust_heap_cleanly() {
    let noop = r#"module Main where
  import Data.Mutable.Vec
  main :: Unit ->{Mut r} Int
  main u =
    let v = vec-new () in
    let r1 = vec-reserve v 0 in
    let p = vec-push v (1 :: Int) in
    let r2 = vec-reserve v 0 in
    if vec-length v == 1 then 0 else 1
"#;
    let dir = project("mut-vec-reserve-zero", noop);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);

    assert_mutable_exhausts_heap(
        "mut-vec-reserve-empty-2p63",
        r#"module Main where
  import Data.Mutable.Vec
  main :: Unit ->{Mut r} Int
  main u =
    let v = vec-new () in
    let r = vec-reserve v 9223372036854775808 in
    let p = vec-push v (0 :: Int) in
    0
"#,
    );

    assert_mutable_exhausts_heap(
        "mut-vec-reserve-nonempty-overflow",
        r#"module Main where
  import Data.Mutable.Vec
  main :: Unit ->{Mut r} Int
  main u =
    let v = vec-from-list (Cons (1 :: Int) (Cons 2 Nil)) in
    let r = vec-reserve v 18446744073709551614 in
    0
"#,
    );

    assert_mutable_exhausts_heap(
        "mut-deque-with-capacity-2p63",
        r#"module Main where
  import Data.Mutable.Deque
  main :: Unit ->{Mut r} Int
  main u =
    let q = deque-with-capacity 9223372036854775808 in
    let p = deque-push-back q (0 :: Int) in
    0
"#,
    );

    assert_mutable_exhausts_heap(
        "mut-heap-with-capacity-2p63",
        r#"module Main where
  import Data.Mutable.Heap
  main :: Unit ->{Mut r} Int
  main u =
    let h = heap-with-capacity 9223372036854775808 in
    let p = heap-push h (0 :: Int) in
    0
"#,
    );

    assert_mutable_exhausts_heap(
        "mut-array-new-2p63",
        r#"module Main where
  import Data.Mutable.Array
  main :: Unit ->{Mut r} Int
  main u =
    let a = mut-array-new 9223372036854775808 (0 :: Int) in
    0
"#,
    );

    assert_mutable_exhausts_heap(
        "mut-union-find-new-2p63",
        r#"module Main where
  import Data.Mutable.UnionFind
  main :: Unit ->{Mut r} Int
  main u =
    let uf = union-find-new 9223372036854775808 in
    0
"#,
    );
}
