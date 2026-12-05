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

  get-al-cell :: ArrayList (ArrayList Int) -> Nat -> Nat -> Int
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
  import Algebra.Semigroup
  import Relation.Eq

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
      case vector-get v i of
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

  get-vec-cell :: Vector (Vector Int) -> Nat -> Nat -> Int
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
  import Algebra.Arithmetic
  import Relation.Ord

  mut-loop :: forall (r :: Region). Nat -> Nat -> Vec r Int ->{Mut r} Unit
  mut-loop k i v =
    if k == 0 then ()
    else
      let ni = if i + 17 < 4096 then i + 17 else (i + 17) - 4096 in
      let _ = vec-set v i (nat-to-int k) in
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
  import Algebra.Arithmetic
  import Relation.Ord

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
      al-loop (k - 1) ni (unwrap-al (arraylist-set xs i (nat-to-int k)))

  vec-loop :: Nat -> Nat -> Vector Int -> Vector Int
  vec-loop k i xs =
    if k == 0 then xs
    else
      let ni = if i + 17 < 4096 then i + 17 else (i + 17) - 4096 in
      vec-loop (k - 1) ni (unwrap-vec (vector-set xs i (nat-to-int k)))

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
fn vector_kernel_bv_decide_negative_mutation() {
    // Positive: verify all 5 `by bv_decide` theorems directly over the shipped
    // `Data.Vector.Kernel` functions used by `Data.Vector`.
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

  main :: Int
  main = 0
"#,
        )],
    );
    common::check(&dir, "Main.cinch").unwrap_or_else(|e| panic!("vector-kernel-bv-proofs: {e}"));
    common::cleanup(&dir);

    // Negative mutation test: breaking the RRB midpoint split shift (`>> 2` instead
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
}
