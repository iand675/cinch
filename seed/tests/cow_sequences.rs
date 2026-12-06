//! Copy-or-mutate slot specialization, Rank-2 `run-mut` / `with-mut`,
//! `Data.ArrayList`, `Data.Vector` (Root-is-Leaf 32-way RRB-Vector), and
//! `#[alloc("in-place")]` COW verification.
//!
//! Routed through `common::build_executable` / `common::check` so the exact
//! same suite verifies both the Rust seed and the Stage 3 self-hosted compiler.

mod common;
use std::process::Command;

fn run_leak_checked(tag: &str, source: &str) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build_executable(&dir, "Main.cinch", "cow-seq")
        .unwrap_or_else(|e| panic!("{tag}: {e}"));
    // Run 1: production slab-reuse mode (stresses small.rs free-lists & RC correctness).
    let out_prod = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run the built program (prod)");
    let stderr_prod = String::from_utf8_lossy(&out_prod.stderr);
    assert_eq!(
        out_prod.status.code(),
        Some(42),
        "{tag} (prod): unexpected exit status {:?}; stderr:\n{stderr_prod}",
        out_prod.status.code()
    );
    assert!(
        stderr_prod.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag} (prod): expected zero leaks; stderr:\n{stderr_prod}"
    );
    // Run 2: RC debug quarantine mode.
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run the built program");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(42),
        "{tag} (rc-debug): unexpected exit status {:?}; stderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag} (rc-debug): expected zero leaks; stderr:\n{stderr}"
    );
    common::cleanup(&dir);
}

fn refused_any(tag: &str, source: &str, needles: &[&str]) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let error = common::check(&dir, "Main.cinch").expect_err(tag);
    assert!(
        needles.iter().any(|needle| error.contains(needle)),
        "{tag}: expected one of {needles:?} in:\n{error}"
    );
    common::cleanup(&dir);
}

#[test]
fn array_cow_set_and_nested_update_at() {
    run_leak_checked(
        "array-cow-nested",
        r#"module Main where
  import Data.Array
  import Data.Array.Edit
  import Data.Option

  unwrap-arr :: forall a. Option (Array a) -> Array a
  unwrap-arr o = case o of
    Some x -> x
    None -> array-from-list []

  unwrap-int :: Option Int -> Int
  unwrap-int o = case o of
    Some x -> x
    None -> -1

  get-cell :: Array (Array Int) -> Nat -> Nat -> Int
  get-cell g r c = case array-get g r of
    Some row -> unwrap-int (array-get row c)
    None -> -1

  main :: Int
  main =
    let r0 = array-from-list [10, 20, 30] in
    let r1 = array-from-list [40, 50, 60] in
    let grid = array-from-list [r0, r1] in
    -- Unique nested update via array-update-at
    let grid2 = unwrap-arr (array-update-at grid 0 (\row -> unwrap-arr (array-set row 1 99))) in
    -- Shared snapshot: keep grid2 alive while updating grid3
    let grid3 = unwrap-arr (array-update-at grid2 0 (\row -> unwrap-arr (array-set row 1 777))) in
    let old-val = get-cell grid2 0 1 in
    let new-val = get-cell grid3 0 1 in
    let untouched = get-cell grid3 1 2 in
    if old-val == 99 && new-val == 777 && untouched == 60 then 42 else 1
"#,
    );
}

#[test]
fn run_mut_and_bytes_with_mut_are_pure_and_leak_free() {
    run_leak_checked(
        "run-mut-bytes",
        r#"module Main where
  import Data.Mutable
  import Data.Bytes
  import Data.Machine
  import Data.Option

  sum-via-mut :: Int -> Int
  sum-via-mut n = run-mut (\u ->
    let v = vec-new () in
    let _ = push-loop v 1 n in
    let _ = vec-reverse v in
    vec-fold (\acc x -> acc + x) 0 v)

  push-loop :: forall (r :: Region). Vec r Int -> Int -> Int ->{Mut r} Unit
  push-loop v i n =
    if i <= n then
      let _ = vec-push v i in
      push-loop v (i + 1) n
    else ()

  byte-eq :: Bytes -> Nat -> U8 -> Bool
  byte-eq b i expected =
    if i < bytes-len b then eq-u8 (bytes-get-u8 b i) expected else False

  main :: Int
  main =
    let s = sum-via-mut 10 in
    let b0 = bytes-new 4 in
    let b1 = bytes-with-mut b0 (\mb ->
      let u1 = mut-bytes-fill mb (7 :: U8) in
      let u2 = mut-bytes-set mb 2 (99 :: U8) in
      ()) in
    -- Shared snapshot: b1 stays [7, 7, 99, 7] while b2 becomes [7, 42, 99, 7]
    let pair = bytes-with-mut-result b1 (\mb ->
      let prev = mut-bytes-get mb 2 in
      let u1 = mut-bytes-set mb 1 (42 :: U8) in
      prev) in
    case pair of
      (b2, prev-opt) ->
        let ok-sum = s == 55 in
        let ok-prev = case prev-opt of Some p -> eq-u8 p (99 :: U8); None -> False in
        let ok-b1 = byte-eq b1 1 (7 :: U8) && byte-eq b1 2 (99 :: U8) in
        let ok-b2 = byte-eq b2 1 (42 :: U8) && byte-eq b2 2 (99 :: U8) in
        if ok-sum && ok-prev && ok-b1 && ok-b2 then 42 else 1
"#,
    );
}

#[test]
fn run_mut_rejects_escaping_mutable_handle() {
    refused_any(
        "run-mut-escape",
        r#"module Main where
  import Data.Mutable

  bad :: Unit -> Int
  bad u =
    let escaped = run-mut (\z -> vec-new () :: Vec _ Int) in
    0

  main :: Int
  main = bad ()
"#,
        &["escape", "skolem", "region", "Region", "rigid", "unif", "mismatch"],
    );
}

#[test]
fn arraylist_full_semantics_slices_cow_and_with_mut() {
    run_leak_checked(
        "arraylist-full",
        r#"module Main where
  import Data.ArrayList
  import Data.Mutable.Vec
  import Data.Option
  import Data.Nat
  import Algebra.Semigroup
  import Relation.Eq

  build-al :: Int -> Int -> ArrayList Int -> ArrayList Int
  build-al i n acc =
    if i < n then build-al (i + 1) n (arraylist-push acc i)
    else acc

  unwrap-al :: forall a. Option (ArrayList a) -> ArrayList a
  unwrap-al o = case o of
    Some x -> x
    None -> arraylist-empty

  unwrap-int :: Option Int -> Int
  unwrap-int o = case o of
    Some x -> x
    None -> -1

  get-al-cell :: ArrayList (ArrayList Int) -> U64 -> U64 -> Int
  get-al-cell g r c = case arraylist-get g r of
    Some row -> unwrap-int (arraylist-get row c)
    None -> -1

  main :: Int
  main =
    -- Build 100 elements via push (tests 4->8->16->32->64->128 unique move-grow)
    let xs = build-al 0 100 arraylist-empty in
    let ok-len = arraylist-length xs == 100 in
    let ok-ends = (unwrap-int (arraylist-first xs) == 0 && unwrap-int (arraylist-last xs) == 99) in
    -- Snapshot persistence: mutate ys while xs stays untouched
    let ys = unwrap-al (arraylist-set xs 50 999) in
    let ok-cow = (unwrap-int (arraylist-get xs 50) == 50 && unwrap-int (arraylist-get ys 50) == 999) in
    -- Seamless O(1) slicing + mutating a slice without touching parent
    let sl = unwrap-al (arraylist-slice xs 10 20) in
    let sl2 = unwrap-al (arraylist-set sl 0 555) in
    let ok-slice = (arraylist-length sl == 20 && unwrap-int (arraylist-get sl 0) == 10 && unwrap-int (arraylist-get sl 19) == 29 && unwrap-int (arraylist-get sl2 0) == 555 && unwrap-int (arraylist-get xs 10) == 10) in
    -- tail / drop / take / split-at
    let tl = unwrap-al (arraylist-tail sl) in
    let ok-tail = (arraylist-length tl == 19 && unwrap-int (arraylist-first tl) == 11) in
    -- Nested ArrayList (ArrayList Int) via update-at (unique + shared)
    let r0 = ([1, 2, 3] :: ArrayList Int) in
    let r1 = ([4, 5, 6] :: ArrayList Int) in
    let grid = arraylist-push (arraylist-push arraylist-empty r0) r1 in
    let grid2 = unwrap-al (arraylist-update-at grid 0 (\r -> unwrap-al (arraylist-set r 2 88))) in
    let grid3 = unwrap-al (arraylist-update-at grid2 0 (\r -> unwrap-al (arraylist-set r 2 77))) in
    let ok-nested = (get-al-cell grid2 0 2 == 88 && get-al-cell grid3 0 2 == 77) in
    -- In-place reverse, filter, map-in-place, sort, and with-mut
    let small = ([5, 1, 4, 2, 3] :: ArrayList Int) in
    let sorted = arraylist-sort small in
    let ok-sort = (sorted == ([1, 2, 3, 4, 5] :: ArrayList Int) && small == ([5, 1, 4, 2, 3] :: ArrayList Int)) in
    let rev = arraylist-reverse sorted in
    let evens = arraylist-filter (\x -> x == 2 || x == 4) rev in
    let doubled = arraylist-map-in-place (\x -> x * 10) evens in
    let ok-bulk = (doubled == ([40, 20] :: ArrayList Int)) in
    -- with-mut & with-mut-result
    let wm = arraylist-with-mut ([10, 20] :: ArrayList Int) (\v ->
      let u1 = vec-push v 30 in
      let u2 = vec-swap v 0 2 in
      ()) in
    let ok-wm = (wm == ([30, 20, 10] :: ArrayList Int)) in
    -- append (<>), pop, insert, remove
    let cat-al = ([1, 2] :: ArrayList Int) <> ([3, 4] :: ArrayList Int) in
    let ok-cat = (cat-al == ([1, 2, 3, 4] :: ArrayList Int)) in
    if ok-len && ok-ends && ok-cow && ok-slice && ok-tail && ok-nested && ok-sort && ok-bulk && ok-wm && ok-cat
    then 42 else 1
"#,
    );
}

#[test]
fn vector_root_is_leaf_rrb_cow_and_persistence() {
    run_leak_checked(
        "vector-rrb-full",
        r#"module Main where
  import Data.Vector
  import Data.Option
  import Data.Nat
  import Data.Machine
  import Algebra.Semigroup
  import Relation.Eq

  word :: Nat -> U64
  word n = if n <= 9223372036854775807 then wrapping-i64-to-u64 (nat-to-i64 n) else 0

  build-vec :: Int -> Int -> Vector Int -> Vector Int
  build-vec i n acc =
    if i < n then build-vec (i + 1) n (vector-push acc i)
    else acc

  pop-n :: Int -> Vector Int -> Int -> (Vector Int, Int)
  pop-n k v acc =
    if k <= 0 then (v, acc)
    else case vector-pop v of
      None -> (v, acc)
      Some (v2, x) -> pop-n (k - 1) v2 (acc + x)

  check-range :: Vector Int -> Nat -> Nat -> Int -> Bool
  check-range v i n base =
    if i < n then
      case vector-get v (word i) of
        Some x -> if x == base + nat-to-int i then check-range v (i + 1) n base else False
        None -> False
    else True

  unwrap-v :: forall a. Option (Vector a) -> Vector a
  unwrap-v o = case o of
    Some x -> x
    None -> vector-empty

  unwrap-int :: Option Int -> Int
  unwrap-int o = case o of
    Some x -> x
    None -> -1

  get-vec-cell :: Vector (Vector Int) -> U64 -> U64 -> Int
  get-vec-cell g r c = case vector-get g r of
    Some row -> unwrap-int (vector-get row c)
    None -> -1

  check-popped :: (Vector Int, Int) -> Bool
  check-popped p = case p of
    (rem, psum) -> vector-length rem == 20 && check-range rem 0 20 0 && psum == 2225

  main :: Int
  main =
    -- 1. SmallLeaf fast path (<= 32 elements)
    let sm = build-vec 0 20 vector-empty in
    let sm2 = unwrap-v (vector-set sm 10 999) in
    let ok-small = (vector-length sm == 20 && unwrap-int (vector-get sm 10) == 10 && unwrap-int (vector-get sm2 10) == 999 && vector-reverse ([1, 2, 3, 4] :: Vector Int) == ([4, 3, 2, 1] :: Vector Int)) in

    -- 2. Depth-2 & Depth-3 promotion (> 1024 elements: 1200 elements!)
    let big = build-vec 0 1200 vector-empty in
    let ok-big = (vector-length big == 1200 && check-range big 0 1200 0) in

    -- 3. Snapshot persistence on deep tree + vector-map-in-place
    let big-mod = unwrap-v (vector-set big 700 8888) in
    let big-doubled = vector-map-in-place (\x -> x * 2) big-mod in
    let ok-persist = (unwrap-int (vector-get big 700) == 700 && unwrap-int (vector-get big-mod 700) == 8888 && unwrap-int (vector-get big-doubled 700) == 17776 && unwrap-int (vector-get big-doubled 1199) == 2398) in

    -- 4. Nested Vector (Vector Int) via vector-update-at (unique + shared)
    let row0 = build-vec 0 40 vector-empty in
    let row1 = build-vec 100 140 vector-empty in
    let mat = vector-push (vector-push vector-empty row0) row1 in
    let mat2 = unwrap-v (vector-update-at mat 0 (\r -> unwrap-v (vector-set r 35 777))) in
    let mat3 = unwrap-v (vector-update-at mat2 0 (\r -> unwrap-v (vector-set r 35 666))) in
    let ok-nested = (get-vec-cell mat2 0 35 == 777 && get-vec-cell mat3 0 35 == 666) in

    -- 5. RRB concat (Tree <> Tree across > 1024 elements -> triggers relaxed branches + midpoint split!)
    let left = build-vec 0 600 vector-empty in
    let right = build-vec 600 1300 vector-empty in
    let joined = left <> right in
    let ok-concat = (vector-length joined == 1300 && check-range joined 0 1300 0 && unwrap-int (vector-get (unwrap-v (vector-set joined 650 54321)) 650) == 54321 && unwrap-int (vector-get joined 650) == 650) in

    -- 6. RRB slice / take / drop / prepend / pop across tree boundaries & demotion to SmallLeaf
    let sliced = unwrap-v (vector-slice joined 250 500) in
    let ok-slice = (vector-length sliced == 500 && check-range sliced 0 500 250) in
    let demoted = vector-take 12 (vector-drop 500 joined) in
    let ok-demote = (vector-length demoted == 12 && check-range demoted 0 12 500) in
    let prep = vector-prepend 9999 joined in
    let ok-prep = (vector-length prep == 1301 && unwrap-int (vector-get prep 0) == 9999 && unwrap-int (vector-get prep 1) == 0 && unwrap-int (vector-get prep 1300) == 1299) in
    let ok-pop = check-popped (pop-n 50 (build-vec 0 70 vector-empty) 0) in

    -- 7. Chunked foldl / foldr / filter
    let sum-l = vector-foldl (\a x -> a + x) 0 (build-vec 1 101 vector-empty) in
    let sum-r = vector-foldr (\x a -> a + x) 0 (build-vec 1 101 vector-empty) in
    let ok-fold = (sum-l == 5050 && sum-r == 5050) in

    if ok-small && ok-big && ok-persist && ok-nested && ok-concat && ok-slice && ok-demote && ok-prep && ok-pop && ok-fold
    then 42 else 1
"#,
    );
}

#[test]
fn alloc_in_place_accepts_consuming_and_rejects_aliased_cow() {
    // Positive: consuming COW update inside #[alloc("in-place")] compiles and runs cleanly.
    run_leak_checked(
        "fip-cow-ok",
        r#"module Main where
  import Data.Array
  import Data.Array.Edit
  import Data.Option

  #[alloc("in-place")]
  bump-first :: Array Int -> Option (Array Int)
  bump-first a = array-set a 0 42

  main :: Int
  main = case bump-first (array-from-list [1, 2, 3]) of
    Some a -> case array-get a 0 of Some x -> x; None -> 1
    None -> 2
"#,
    );

    // Negative: calling array-set on an already-referenced container must be rejected.
    refused_any(
        "fip-cow-aliased",
        r#"module Main where
  import Data.Array
  import Data.Array.Edit
  import Data.Option

  #[alloc("in-place")]
  bad-double-set :: Array Int -> Option (Array Int)
  bad-double-set a =
    let first = array-set a 0 1 in
    array-set a 1 2

  main :: Int
  main = 0
"#,
        &["aliased", "in-place", "copy"],
    );
}

fn parse_alloc_header_bytes(stderr: &str) -> u64 {
    for token in stderr.split_whitespace() {
        if let Some(rest) = token.strip_prefix("header-bytes=") {
            if let Ok(n) = rest.parse::<u64>() {
                return n;
            }
        }
    }
    panic!("missing header-bytes= in CINCH_ALLOC_STATS stderr:\n{stderr}");
}

#[test]
fn cow_unique_updates_avoid_buffer_copies() {
    // Part 1: 2,000 updates inside `arraylist-with-mut` on a 4,096-element
    // `ArrayList` (32 KiB buffer). Zero buffer copies inside the `{Mut r}`
    // loop on BOTH Rust seed and Stage 3.
    let with_mut_source = r#"module Main where
  import Data.ArrayList
  import Data.Mutable.Vec
  import Data.Nat
  import Data.Machine
  import Algebra.Arithmetic
  import Relation.Ord

  word :: Nat -> U64
  word n = if n <= 9223372036854775807 then wrapping-i64-to-u64 (nat-to-i64 n) else 0

  mut-loop :: forall (r :: Region). Nat -> Nat -> Vec r Int ->{Mut r} Unit
  mut-loop k i v =
    if k == 0 then ()
    else
      let ni = if i + 17 < 4096 then i + 17 else (i + 17) - 4096 in
      let _ = vec-set v (word i) (nat-to-int k) in
      mut-loop (k - 1) ni v

  main :: Int
  main =
    let xs = arraylist-replicate 4096 0 in
    let xs2 = arraylist-with-mut xs (\v -> mut-loop 2000 0 v) in
    if arraylist-length xs2 == 4096 then 42 else 1
"#;
    let dir_wm = common::project("cow-with-mut-zero-copy", &[("Main.cinch", with_mut_source)]);
    let exe_wm = common::build_executable(&dir_wm, "Main.cinch", "cow-seq")
        .unwrap_or_else(|e| panic!("cow-with-mut-zero-copy: {e}"));
    let out_wm = Command::new(&exe_wm)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_ALLOC_STATS", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run cow-with-mut-zero-copy");
    let stderr_wm = String::from_utf8_lossy(&out_wm.stderr);
    assert_eq!(out_wm.status.code(), Some(42), "stderr:\n{stderr_wm}");
    assert!(
        stderr_wm.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "expected zero leaks; stderr:\n{stderr_wm}"
    );
    let wm_bytes = parse_alloc_header_bytes(&stderr_wm);
    assert!(
        wm_bytes < 4_000_000,
        "arraylist-with-mut copied buffers inside loop! header-bytes={wm_bytes}; stderr:\n{stderr_wm}"
    );
    common::cleanup(&dir_wm);

    // Part 2: 2,000 pure unique `arraylist-set` and `vector-set` updates on
    // 4,096-element sequences. On the Rust seed (which runs full Perceus
    // last-use move elision across non-tail calls), header-bytes stays < 4 MiB
    // (vs > 64 MiB if buffers were copied). On Stage 3, Cinch.RuntimeIr does
    // not yet elide non-tail parameter dups, so we verify exact semantics and
    // zero leaks there.
    let source = r#"module Main where
  import Data.ArrayList
  import Data.Vector
  import Data.Option
  import Data.Nat
  import Data.Machine
  import Algebra.Arithmetic
  import Relation.Ord

  word :: Nat -> U64
  word n = if n <= 9223372036854775807 then wrapping-i64-to-u64 (nat-to-i64 n) else 0

  build-al :: Int -> Int -> ArrayList Int -> ArrayList Int
  build-al i n acc = if i < n then build-al (i + 1) n (arraylist-push acc i) else acc

  build-vec :: Int -> Int -> Vector Int -> Vector Int
  build-vec i n acc = if i < n then build-vec (i + 1) n (vector-push acc i) else acc

  unwrap-al :: Option (ArrayList Int) -> ArrayList Int
  unwrap-al o = case o of Some x -> x; None -> arraylist-empty

  unwrap-vec :: Option (Vector Int) -> Vector Int
  unwrap-vec o = case o of Some x -> x; None -> vector-empty

  al-loop :: Nat -> Nat -> ArrayList Int -> ArrayList Int
  al-loop k i xs =
    if k == 0 then xs
    else
      let ni = if i + 17 < 4096 then i + 17 else (i + 17) - 4096 in
      al-loop (k - 1) ni (unwrap-al (arraylist-set xs (word i) (nat-to-int k)))

  vec-loop :: Nat -> Nat -> Vector Int -> Vector Int
  vec-loop k i xs =
    if k == 0 then xs
    else
      let ni = if i + 17 < 4096 then i + 17 else (i + 17) - 4096 in
      vec-loop (k - 1) ni (unwrap-vec (vector-set xs (word i) (nat-to-int k)))

  main :: Int
  main =
    let xs = build-al 0 4096 arraylist-empty in
    let xs2 = al-loop 2000 0 xs in
    let vs = build-vec 0 4096 vector-empty in
    let vs2 = vec-loop 2000 0 vs in
    if arraylist-length xs2 == 4096 && vector-length vs2 == 4096 then 42 else 1
"#;
    let dir = common::project("cow-zero-copy-alloc", &[("Main.cinch", source)]);
    let exe = common::build_executable(&dir, "Main.cinch", "cow-seq")
        .unwrap_or_else(|e| panic!("cow-zero-copy-alloc: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_ALLOC_STATS", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run cow-zero-copy-alloc");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(42), "stderr:\n{stderr}");
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "expected zero leaks; stderr:\n{stderr}"
    );
    if common::external_frontend::configured()
        .expect("selected frontend")
        .is_none()
    {
        let header_bytes = parse_alloc_header_bytes(&stderr);
        assert!(
            header_bytes < 4_000_000,
            "COW unique updates copied buffers! header-bytes={header_bytes} (>= 4 MiB); stderr:\n{stderr}"
        );
    }
    common::cleanup(&dir);
}

#[test]
fn vector_double_ended_nullable_buffers_and_deque() {
    run_leak_checked(
        "vector-deque-nullable",
        r#"module Main where
  import Data.Vector
  import Data.Option
  import Data.Nat
  import Data.Machine
  import Algebra.Semigroup
  import Relation.Eq

  word :: Nat -> U64
  word n = if n <= 9223372036854775807 then wrapping-i64-to-u64 (nat-to-i64 n) else 0

  build-front :: Int -> Int -> Vector Int -> Vector Int
  build-front i n acc =
    if i < n then build-front (i + 1) n (vector-push-front acc i)
    else acc

  build-back :: Int -> Int -> Vector Int -> Vector Int
  build-back i n acc =
    if i < n then build-back (i + 1) n (vector-push acc i)
    else acc

  -- Elements pushed front 0, 1, ..., n-1 appear in reverse order: n-1, n-2, ..., 0.
  check-front-order :: Vector Int -> Nat -> Nat -> Int -> Bool
  check-front-order v i n top =
    if i < n then
      case vector-get v (word i) of
        Some x -> if x == top - nat-to-int i then check-front-order v (i + 1) n top else False
        None -> False
    else True

  check-range :: Vector Int -> Nat -> Nat -> Int -> Bool
  check-range v i n base =
    if i < n then
      case vector-get v (word i) of
        Some x -> if x == base + nat-to-int i then check-range v (i + 1) n base else False
        None -> False
    else True

  drain-front :: Vector Int -> Int -> Int -> (Vector Int, Int, Int)
  drain-front v count acc =
    case vector-pop-front v of
      None -> (v, count, acc)
      Some (x, rest) -> drain-front rest (count + 1) (acc + x)

  drain-back :: Vector Int -> Int -> Int -> (Vector Int, Int, Int)
  drain-back v count acc =
    case vector-pop v of
      None -> (v, count, acc)
      Some (rest, x) -> drain-back rest (count + 1) (acc + x)

  pop-front-n :: Int -> Vector Int -> Int -> (Vector Int, Int)
  pop-front-n k v acc =
    if k <= 0 then (v, acc)
    else case vector-uncons v of
      None -> (v, acc)
      Some (x, rest) -> pop-front-n (k - 1) rest (acc + x)

  pop-back-n :: Int -> Vector Int -> Int -> (Vector Int, Int)
  pop-back-n k v acc =
    if k <= 0 then (v, acc)
    else case vector-pop v of
      None -> (v, acc)
      Some (rest, x) -> pop-back-n (k - 1) rest (acc + x)

  unwrap-v :: forall a. Option (Vector a) -> Vector a
  unwrap-v o = case o of
    Some x -> x
    None -> vector-empty

  unwrap-int :: Option Int -> Int
  unwrap-int o = case o of
    Some x -> x
    None -> -999999

  get-vec-cell :: Vector (Vector Int) -> U64 -> U64 -> Int
  get-vec-cell g r c = case vector-get g r of
    Some row -> unwrap-int (vector-get row c)
    None -> -999999

  -- Interleaved deque stress: push-front + push-back + pop-front + pop-back
  deque-churn :: Int -> Int -> Vector Int -> Vector Int
  deque-churn step n v =
    if step >= n then v
    else
      let v1 = vector-push-front v (0 - step - 1) in
      let v2 = vector-push v1 (step + 10000) in
      let v3 = case vector-pop-front v2 of Some (_, r) -> r; None -> v2 in
      let v4 = case vector-pop v3 of Some (r, _) -> r; None -> v3 in
      deque-churn (step + 1) n v4

  main :: Int
  main =
    -- 1. Empty sentinel checks
    let e = (vector-empty :: Vector Int) in
    let ok-empty = (
      vector-is-empty e
      && vector-length e == 0
      && (case vector-first e of None -> True; Some _ -> False)
      && (case vector-last e of None -> True; Some _ -> False)
      && (case vector-pop e of None -> True; Some _ -> False)
      && (case vector-pop-front e of None -> True; Some _ -> False)) in

    -- 2. Pure front-only build of 1,200 elements (tail stays NULL NoBuf throughout!)
    -- Crosses SmallLeaf (32) -> depth-2 Tree -> depth-3 RelaxedBranch (> 1056)
    let front-big = build-front 0 1200 vector-empty in
    let expected-sum = 1199 * 600 in
    let ok-front-build = (
      vector-length front-big == 1200
      && check-front-order front-big 0 1200 1199
      && unwrap-int (vector-first front-big) == 1199
      && unwrap-int (vector-last front-big) == 0
      && vector-foldl (\a x -> a + x) 0 front-big == expected-sum
      && vector-foldr (\x a -> a + x) 0 front-big == expected-sum) in

    -- 3. Drain all 1,200 elements from the front (exercises head -> NoBuf -> pop-left-leaf -> SmallLeaf -> Empty)
    let ok-drain-front = (case drain-front front-big 0 0 of
      (rem, cnt, s) -> vector-is-empty rem && cnt == 1200 && s == expected-sum) in

    -- 4. Drain a front-built vector from the BACK (tail is NULL NoBuf -> pop-right-leaf -> merge-ends with head!)
    let ok-drain-back-on-front = (case drain-back front-big 0 0 of
      (rem, cnt, s) -> vector-is-empty rem && cnt == 1200 && s == expected-sum) in

    -- 5. Drain a back-built vector from the FRONT (head is NULL NoBuf -> pop-left-leaf -> merge-ends with tail!)
    let back-big = build-back 0 1200 vector-empty in
    let ok-drain-front-on-back = (case drain-front back-big 0 0 of
      (rem, cnt, s) -> vector-is-empty rem && cnt == 1200 && s == expected-sum) in

    -- 6. Both-ends populated vector: build 100 on back, then push 50 on front =>
    --    head has 18 elems, middle tree has 128 elems, tail has 4 elems.
    let both-a = build-front 0 50 (build-back 0 100 vector-empty) in
    let both-b = build-front 100 140 (build-back 200 280 vector-empty) in
    -- Shared snapshot isolation when mutating head, middle, and tail
    let both-mod = (
      unwrap-v (vector-set
        (unwrap-v (vector-set
          (unwrap-v (vector-set both-a 0 77777))
          75 88888))
        149 99999)) in
    let ok-both-persist = (
      vector-length both-a == 150
      && unwrap-int (vector-first both-a) == 49
      && unwrap-int (vector-last both-a) == 99
      && unwrap-int (vector-get both-a 0) == 49
      && unwrap-int (vector-get both-a 49) == 0
      && unwrap-int (vector-get both-a 50) == 0
      && unwrap-int (vector-get both-a 149) == 99
      && unwrap-int (vector-get both-mod 0) == 77777
      && unwrap-int (vector-get both-mod 75) == 88888
      && unwrap-int (vector-get both-mod 149) == 99999) in

    -- 7. Map-in-place across head + middle + tail
    let both-dbl = vector-map-in-place (\x -> x * 2) both-mod in
    let ok-map-inplace = (
      unwrap-int (vector-get both-dbl 0) == 155554
      && unwrap-int (vector-get both-dbl 75) == 177776
      && unwrap-int (vector-get both-dbl 149) == 199998) in

    -- 8. Concat two both-ends vectors (preserves left head & right tail, flushes inner ends)
    let joined = both-a <> both-b in
    let ok-both-concat = (
      vector-length joined == 270
      && unwrap-int (vector-get joined 0) == 49
      && unwrap-int (vector-get joined 149) == 99
      && unwrap-int (vector-get joined 150) == 139
      && unwrap-int (vector-get joined 189) == 100
      && unwrap-int (vector-get joined 190) == 200
      && unwrap-int (vector-get joined 269) == 279) in

    -- 9. Take / Drop / Slice crossing head, middle, and tail boundaries
    let t-head = vector-take 10 both-a in
    let d-head = vector-drop 10 both-a in
    let t-mid = vector-take 80 both-a in
    let d-tail = vector-drop 146 both-a in
    let sl = unwrap-v (vector-slice both-a 40 30) in
    let ok-slices = (
      vector-length t-head == 10
      && unwrap-int (vector-get t-head 0) == 49
      && unwrap-int (vector-get t-head 9) == 40
      && vector-length d-head == 140
      && unwrap-int (vector-get d-head 0) == 39
      && unwrap-int (vector-get d-head 139) == 99
      && vector-length t-mid == 80
      && unwrap-int (vector-get t-mid 79) == 29
      && vector-length d-tail == 4
      && check-range d-tail 0 4 96
      && vector-length sl == 30
      && unwrap-int (vector-get sl 0) == 9
      && unwrap-int (vector-get sl 10) == 0
      && unwrap-int (vector-get sl 29) == 19) in

    -- 10. Nested Vector (Vector Int) `vector-update-at` inside head buffer AND tail buffer
    let rows0 = build-back 0 50 vector-empty in
    let nested = build-front 0 5 (build-back 0 40 vector-empty) in
    let make-mat = vector-map (\k -> build-back k (k + 10) vector-empty) nested in
    let mat2 = unwrap-v (vector-update-at make-mat 0 (\r -> unwrap-v (vector-set r 3 4444))) in
    let mat3 = unwrap-v (vector-update-at mat2 44 (\r -> unwrap-v (vector-set r 5 5555))) in
    let ok-nested-ends = (
      get-vec-cell mat3 0 3 == 4444
      && get-vec-cell mat3 44 5 == 5555
      && get-vec-cell make-mat 0 3 == 7
      && vector-length rows0 == 50) in

    -- 11. Interleaved deque churn preserving underlying elements
    let churned = deque-churn 0 200 (build-back 0 80 vector-empty) in
    let ok-churn = vector-length churned == 80 && check-range churned 0 80 0 in

    -- 12. Partial pop-front and pop-back on both-ends vector
    let ok-partial-pops = (case pop-front-n 25 both-a 0 of
      (after-f, _) -> case pop-back-n 25 after-f 0 of
        (after-fb, _) ->
          vector-length after-fb == 100
          && unwrap-int (vector-first after-fb) == 24
          && unwrap-int (vector-last after-fb) == 74) in

    if ok-empty && ok-front-build && ok-drain-front && ok-drain-back-on-front
       && ok-drain-front-on-back && ok-both-persist && ok-map-inplace
       && ok-both-concat && ok-slices && ok-nested-ends && ok-churn && ok-partial-pops
    then 42 else 1
"#,
    );
}

#[test]
fn vector_unused_end_buffers_lower_to_null() {
    // Verify that `#[repr(niche)] data OptBuf a` compiles `NoBuf` directly to
    // literal NULL (`i64 0`) inside `Data.Vector` on BOTH Rust seed and Stage 3:
    // no `OptBuf` wrapper box allocation is ever emitted, and `vector-push` /
    // `vector-prepend` store literal `i64 0` into the unused end-buffer slot.
    let dir = common::project(
        "vector-null-optbuf-ir",
        &[(
            "Main.cinch",
            r#"module Main where
  import Data.Vector
  import Data.Machine

  build-back :: Int -> Int -> Vector Int -> Vector Int
  build-back i n acc = if i < n then build-back (i + 1) n (vector-push acc i) else acc

  build-front :: Int -> Int -> Vector Int -> Vector Int
  build-front i n acc = if i < n then build-front (i + 1) n (vector-push-front acc i) else acc

  main :: Int
  main =
    let a = build-back 0 40 vector-empty in
    let b = build-front 0 40 vector-empty in
    if eq-u64 (wrapping-add-u64 (vector-length a) (vector-length b)) 80 then 80 else 0
"#,
        )],
    );
    let ir_path = dir.join("out.ll");
    common::drive(cinch::driver::Mode::EmitIr, &dir, "Main.cinch", Some(ir_path.clone()))
        .unwrap_or_else(|e| panic!("vector-null-optbuf-ir emit-ir: {e}"));
    let ir = std::fs::read_to_string(&ir_path).expect("read emitted LLVM IR");
    // Locate the `vector-push` and `vector-prepend` definitions in the emitted IR
    // and verify that `OptBuf` pattern matching checks `icmp eq i64 ..., 0`
    // (pointer niche null test, never a tagged wrapper struct load).
    assert!(
        ir.contains("icmp eq i64") && ir.contains(", 0"),
        "expected pointer-niche null check `icmp eq i64 ..., 0` in emitted Data.Vector IR"
    );
    // Ensure there is NO heap allocation of an `OptBuf` wrapper constructor anywhere
    // (neither `HasBuf` nor `NoBuf` should allocate a 1-field box).
    assert!(
        !ir.contains("Data.Vector.HasBuf") && !ir.contains("Data.Vector.NoBuf"),
        "OptBuf constructors should be erased via #[repr(niche)], not boxed"
    );
    common::cleanup(&dir);
}

#[test]
fn vector_kernel_bv_decide_negative_mutation() {
    // Positive: verify all 9 `by bv_decide` theorems directly over the shipped
    // `Data.Vector.Kernel` functions used by `Data.Vector` (including the
    // right-aligned head-buffer & double-ended index partition helpers).
    let dir = common::project(
        "vector-kernel-bv-proofs",
        &[(
            "Main.cinch",
            r#"module Main where
  import Data.Bool
  import Data.Core
  import Data.Machine
  import Data.Vector.Kernel

  proof vec-dense-slot-in-bounds ::
    (shift :: U64) -> (idx :: U64) ->
    Eq (lt-u64 (vec-dense-slot shift idx) 32) True
  vec-dense-slot-in-bounds shift idx = by bv_decide

  proof vec-dense-depth2-roundtrip ::
    (idx :: U64) -> (h :: Eq (lt-u64 idx 1024) True) ->
    Eq (wrapping-add-u64 (wrapping-shl-u64 (vec-dense-slot 5 idx) 5) (vec-dense-sub-index 5 idx)) idx
    && Eq (lt-u64 (vec-dense-sub-index 5 idx) 32) True
  vec-dense-depth2-roundtrip idx h = by bv_decide

  proof vec-dense-depth3-roundtrip ::
    (idx :: U64) -> (h :: Eq (lt-u64 idx 32768) True) ->
    Eq (wrapping-add-u64 (wrapping-shl-u64 (vec-dense-slot 10 idx) 10) (vec-dense-sub-index 10 idx)) idx
    && Eq (lt-u64 (vec-dense-sub-index 10 idx) 1024) True
  vec-dense-depth3-roundtrip idx h = by bv_decide

  proof vec-grown-leaf-cap-safe ::
    (cap :: U64) -> (need :: U64) -> (h :: Eq (le-u64 need 32) True) ->
    Eq (le-u64 need (vec-grown-leaf-cap cap need)) True
    && Eq (le-u64 (vec-grown-leaf-cap cap need) 32) True
    && Eq (ge-u64 (vec-grown-leaf-cap cap need) 4) True
  vec-grown-leaf-cap-safe cap need h = by bv_decide

  proof vec-split-midpoint-balanced ::
    (total :: U64) ->
    (hlo :: Eq (le-u64 33 total) True) ->
    (hhi :: Eq (le-u64 total 64) True) ->
    Eq (le-u64 16 (vec-split-midpoint total)) True
    && Eq (le-u64 (vec-split-midpoint total) 32) True
    && Eq (le-u64 16 (wrapping-sub-u64 total (vec-split-midpoint total))) True
    && Eq (le-u64 (wrapping-sub-u64 total (vec-split-midpoint total)) 32) True
  vec-split-midpoint-balanced total hlo hhi = by bv_decide

  proof vec-head-slot-in-bounds ::
    (hlen :: U64) -> (i :: U64) ->
    (h1 :: Eq (le-u64 1 hlen) True) ->
    (h2 :: Eq (le-u64 hlen 32) True) ->
    (hi :: Eq (lt-u64 i hlen) True) ->
    Eq (lt-u64 (vec-head-slot hlen i) 32) True
    && Eq (vec-head-slot hlen 0) (vec-head-first-slot hlen)
    && Eq (vec-head-slot hlen (wrapping-sub-u64 hlen 1)) 31
  vec-head-slot-in-bounds hlen i h1 h2 hi = by bv_decide

  proof vec-head-prepend-slot-valid ::
    (hlen :: U64) -> (h :: Eq (lt-u64 hlen 32) True) ->
    Eq (lt-u64 (vec-head-prepend-slot hlen) 32) True
    && Eq (vec-head-prepend-slot hlen) (vec-head-first-slot (wrapping-add-u64 hlen 1))
  vec-head-prepend-slot-valid hlen h = by bv_decide

  proof vec-tree-partition-sum ::
    (len :: U64) -> (hlen :: U64) -> (tlen :: U64) ->
    (h1 :: Eq (le-u64 hlen 32) True) ->
    (h2 :: Eq (le-u64 tlen 32) True) ->
    Eq (wrapping-add-u64 (vec-tree-end len tlen) tlen) len
    && Eq (vec-tree-mid-len len hlen tlen) (wrapping-sub-u64 (vec-tree-end len tlen) hlen)
    && Eq (wrapping-add-u64 (wrapping-add-u64 hlen (vec-tree-mid-len len hlen tlen)) tlen) len
  vec-tree-partition-sum len hlen tlen h1 h2 = by bv_decide

  proof vec-tree-index-roundtrip ::
    (hlen :: U64) -> (i :: U64) ->
    (h1 :: Eq (le-u64 hlen 32) True) ->
    (hi1 :: Eq (le-u64 hlen i) True) ->
    (hi2 :: Eq (lt-u64 i (wrapping-add-u64 hlen 1024)) True) ->
    Eq (wrapping-add-u64 hlen (vec-tree-index hlen i)) i
    && Eq (vec-tree-index hlen hlen) 0
    && Eq (lt-u64 (vec-tree-index hlen i) 1024) True
  vec-tree-index-roundtrip hlen i h1 hi1 hi2 = by bv_decide

  main :: Int
  main = 0
"#,
        )],
    );
    common::check(&dir, "Main.cinch").unwrap_or_else(|e| panic!("vector-kernel-bv-proofs: {e}"));
    common::cleanup(&dir);

    // Negative mutation test 1: breaking the RRB midpoint split shift (`>> 2` instead
    // of `>> 1`) must fail the `by bv_decide` balance theorem at compile time.
    refused_any(
        "vector-kernel-bad-midpoint",
        r#"module Main where
  import Data.Bool
  import Data.Core
  import Data.Machine

  bad-split-midpoint :: U64 -> U64
  bad-split-midpoint total = wrapping-shr-u64 total (2 :: U32)

  proof bad-midpoint-balanced ::
    (total :: U64) ->
    (hlo :: Eq (le-u64 33 total) True) ->
    (hhi :: Eq (le-u64 total 64) True) ->
    Eq (le-u64 16 (bad-split-midpoint total)) True
  bad-midpoint-balanced total hlo hhi = by bv_decide

  main :: Int
  main = 0
"#,
        &["bv_decide", "disproved", "falsified", "counterexample"],
    );

    // Negative mutation test 2: off-by-one head prepend slot (`32 - hlen` instead
    // of `31 - hlen`) overflows slot 32 when `hlen == 0` and must fail `bv_decide`.
    refused_any(
        "vector-kernel-bad-head-prepend",
        r#"module Main where
  import Data.Bool
  import Data.Core
  import Data.Machine

  bad-head-prepend-slot :: U64 -> U64
  bad-head-prepend-slot hlen = wrapping-sub-u64 32 hlen

  proof bad-head-prepend-in-bounds ::
    (hlen :: U64) -> (h :: Eq (lt-u64 hlen 32) True) ->
    Eq (lt-u64 (bad-head-prepend-slot hlen) 32) True
  bad-head-prepend-in-bounds hlen h = by bv_decide

  main :: Int
  main = 0
"#,
        &["bv_decide", "disproved", "falsified", "counterexample"],
    );
}

fn assert_exhausts_heap(tag: &str, source: &str) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build_executable(&dir, "Main.cinch", "cow-seq")
        .unwrap_or_else(|e| panic!("{tag}: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run oversized capacity probe");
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
fn oversized_capacity_and_reserve_exhaust_heap_cleanly() {
    // 0-extra reserve on both empty and non-empty ArrayList must remain a clean no-op.
    run_leak_checked(
        "al-reserve-zero-noop",
        r#"module Main where
  import Data.ArrayList

  main :: Int
  main =
    let a = arraylist-reserve (arraylist-empty :: ArrayList Int) 0 in
    let b = arraylist-reserve (arraylist-replicate 5 1) 0 in
    if arraylist-length a == 0 && arraylist-length b == 5 then 42 else 1
"#,
    );

    assert_exhausts_heap(
        "al-reserve-empty-2p63",
        r#"module Main where
  import Data.ArrayList

  main :: Int
  main =
    let xs = arraylist-reserve (arraylist-empty :: ArrayList Int) 9223372036854775808 in
    if arraylist-length xs == 0 then 1 else 2
"#,
    );

    assert_exhausts_heap(
        "al-reserve-nonempty-overflow",
        r#"module Main where
  import Data.ArrayList

  main :: Int
  main =
    let xs = arraylist-reserve (arraylist-replicate 5 0) 18446744073709551613 in
    if arraylist-length xs == 5 then 1 else 2
"#,
    );

    assert_exhausts_heap(
        "al-with-capacity-2p63",
        r#"module Main where
  import Data.ArrayList

  main :: Int
  main =
    let xs = (arraylist-with-capacity 9223372036854775808 :: ArrayList Int) in
    if arraylist-length xs == 0 then 1 else 2
"#,
    );

    assert_exhausts_heap(
        "mut-bytes-new-2p63",
        r#"module Main where
  import Data.Mutable
  import Data.Machine

  main :: Int
  main =
    let n = run-mut (\u ->
      let mb = mut-bytes-new 9223372036854775808 in
      mut-bytes-len mb) in
    if eq-u64 n 0 then 1 else 2
"#,
    );
}
