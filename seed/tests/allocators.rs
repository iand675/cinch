//! End-to-end tests for:
//! 1. Replaceable `#[global-allocator]` hooks (`"system"`, `"pool(N)"`, custom Cinch hooks)
//! 2. Proven-bound startup pools (`#[global-allocator("pool")]` + `#[alloc("bounded(n)")]`)
//! 3. Zig-style explicit allocator capabilities (`Effect.Allocator`, `Allocator r`)
//! 4. `#[alloc("in-place")]` legacy `#[fip]` rejection
//!
//! Routed through `common::build_executable` / `common::check` so the exact
//! same suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;
use std::process::Command;

fn run_expect(
    tag: &str,
    source: &str,
    expected_code: i32,
    extra_env: &[(&str, &str)],
    check_leak: bool,
) -> String {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build_executable(&dir, "Main.cinch", "alloc-test")
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));
    let mut cmd = Command::new(&exe);
    cmd.env("CINCH_HEAP_LIMIT", "256M");
    if check_leak {
        cmd.env("CINCH_LEAK_CHECK", "1");
        cmd.env("CINCH_RC_DEBUG", "1");
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("run built executable");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: expected exit {expected_code}, got {:?}; stderr:\n{stderr}",
        out.status.code()
    );
    if check_leak {
        assert!(
            stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
            "{tag}: expected zero leaks; stderr:\n{stderr}"
        );
    }
    common::cleanup(&dir);
    stderr
}

fn expect_check_err(tag: &str, source: &str, needles: &[&str]) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let err = common::check(&dir, "Main.cinch")
        .expect_err(&format!("{tag}: expected compile error containing {needles:?}"));
    assert!(
        needles.iter().any(|n| err.contains(n)),
        "{tag}: expected one of {needles:?} in:\n{err}"
    );
    common::cleanup(&dir);
}

fn parse_stat(stderr: &str, key: &str) -> Option<u64> {
    let needle = format!("{key}=");
    let pos = stderr.find(&needle)?;
    let rest = &stderr[pos + needle.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

// =========================================================================
// 1. Replaceable `#[global-allocator]` policies & hooks
// =========================================================================

#[test]
fn global_allocator_system_policy_runs_leak_free() {
    run_expect(
        "global-alloc-system",
        r#"#[global-allocator("system")]
module Main where
  import Data.String (String, string-length)
  import Algebra.Semigroup

  foreign import ccall "cinch_global_allocator_mode" alloc-mode :: Unit ->{IO} I64

  build :: Int -> List Int
  build n =
    if n <= 0 then Nil
    else Cons n (build (n - 1))

  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  main :: Unit ->{IO} Int
  main () =
    let mode = alloc-mode () in
    let xs = build 40 in
    let s = "hello-" <> "system" in
    if mode == 1 && sum-list xs == 820 && string-length s == 12 then 42 else 1
"#,
        42,
        &[],
        true,
    );
}

#[test]
fn global_allocator_explicit_pool_runs_and_overflows_deterministically() {
    let stderr = run_expect(
        "global-alloc-pool-ok",
        r#"#[global-allocator("pool(128K)")]
module Main where
  foreign import ccall "cinch_global_allocator_mode" alloc-mode :: Unit ->{IO} I64

  build :: Int -> List Int
  build n =
    if n <= 0 then Nil
    else Cons n (build (n - 1))

  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  main :: Unit ->{IO} Int
  main () =
    let mode = alloc-mode () in
    let xs = build 100 in
    if mode == 3 && sum-list xs == 5050 then 42 else 1
"#,
        42,
        &[("CINCH_ALLOC_STATS", "1")],
        true,
    );
    let cap = parse_stat(&stderr, "pool-cap").unwrap_or(0);
    assert!(
        cap >= 131072,
        "expected startup pool capacity >= 131072 in stats; stderr:\n{stderr}"
    );

    // Exhausting a tiny 4K startup pool must exit 73 (`EXIT_EXHAUSTED`) with zero OS fallback.
    let overflow_stderr = run_expect(
        "global-alloc-pool-oom",
        r#"#[global-allocator("pool(4K)")]
module Main where
  build :: Int -> List Int
  build n =
    if n <= 0 then Nil
    else Cons n (build (n - 1))

  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  main :: Int
  main = sum-list (build 500)
"#,
        73,
        &[],
        false,
    );
    assert!(
        overflow_stderr.contains("exhausted") || overflow_stderr.contains("pool"),
        "expected pool exhaustion diagnostic; stderr:\n{overflow_stderr}"
    );
}

#[test]
fn global_allocator_proven_bound_auto_pool_sizes_from_main() {
    let stderr = run_expect(
        "global-alloc-pool-auto",
        r#"#[global-allocator("pool")]
module Main where
  #[alloc("bounded(2)")]
  make-pair :: Int -> List Int
  make-pair x = Cons x (Cons (x + 1) Nil)

  #[no-alloc]
  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  #[alloc("bounded(3)")]
  main :: Int
  main =
    let xs = make-pair 20 in
    sum-list xs + 1
"#,
        42,
        &[("CINCH_ALLOC_STATS", "1")],
        true,
    );
    let cap = parse_stat(&stderr, "pool-cap").unwrap_or(0);
    assert!(
        cap >= 65536,
        "expected auto-sized startup pool >= 65536 in stats; stderr:\n{stderr}"
    );
}

#[test]
fn global_allocator_custom_cinch_hooks_run_leak_free() {
    run_expect(
        "global-alloc-custom",
        r#"module Main where
  foreign import ccall "malloc" c-malloc :: U64 ->{IO} U64
  foreign import ccall "free" c-free :: U64 ->{IO} Unit
  foreign import ccall "cinch_global_allocator_mode" alloc-mode :: Unit ->{IO} I64

  #[no-alloc]
  #[global-allocator("alloc")]
  my-alloc :: U64 -> U64 ->{IO} U64
  my-alloc size _align = c-malloc size

  #[no-alloc]
  #[global-allocator("free")]
  my-free :: U64 -> U64 -> U64 ->{IO} Unit
  my-free ptr _size _align = c-free ptr

  build :: Int -> List Int
  build n =
    if n <= 0 then Nil
    else Cons n (build (n - 1))

  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  main :: Unit ->{IO} Int
  main () =
    let mode = alloc-mode () in
    let xs = build 30 in
    if mode == 2 && sum-list xs == 465 then 42 else 1
"#,
        42,
        &[],
        true,
    );
}

#[test]
fn global_allocator_and_legacy_fip_compile_fail_diagnostics() {
    // Missing `#[no-alloc]` on Cinch hook
    expect_check_err(
        "global-alloc-missing-no-alloc",
        r#"module Main where
  #[global-allocator("alloc")]
  my-alloc :: U64 -> U64 -> U64
  my-alloc _ _ = 0

  #[no-alloc]
  #[global-allocator("free")]
  my-free :: U64 -> U64 -> U64 -> Unit
  my-free _ _ _ = ()

  main :: Int
  main = 0
"#,
        &["no-alloc"],
    );

    // Missing `free` hook
    expect_check_err(
        "global-alloc-missing-free",
        r#"module Main where
  #[no-alloc]
  #[global-allocator("alloc")]
  my-alloc :: U64 -> U64 -> U64
  my-alloc _ _ = 0

  main :: Int
  main = 0
"#,
        &["free"],
    );

    // Conflict between preset and custom hooks
    expect_check_err(
        "global-alloc-conflict",
        r#"#[global-allocator("system")]
module Main where
  #[no-alloc]
  #[global-allocator("alloc")]
  my-alloc :: U64 -> U64 -> U64
  my-alloc _ _ = 0

  #[no-alloc]
  #[global-allocator("free")]
  my-free :: U64 -> U64 -> U64 -> Unit
  my-free _ _ _ = ()

  main :: Int
  main = 0
"#,
        &["conflict"],
    );

    // `#[global-allocator("pool")]` requires bounded `main`
    expect_check_err(
        "global-alloc-pool-unbounded",
        r#"#[global-allocator("pool")]
module Main where
  main :: Int
  main = 0
"#,
        &["bounded", "no-alloc"],
    );

    // Legacy `#[fip]` is rejected in favor of `#[alloc("in-place")]`
    expect_check_err(
        "legacy-fip-rejected",
        r#"module Main where
  #[fip]
  id-list :: List Int -> List Int
  id-list xs = xs

  main :: Int
  main = 0
"#,
        &["unknown attribute", "fip"],
    );
}

// =========================================================================
// 2. Zig-style explicit allocator capabilities (`Effect.Allocator`)
// =========================================================================

#[test]
fn allocator_bump_and_evacuation_are_leak_free() {
    run_expect(
        "allocator-bump-evacuate",
        r#"module Main where
  import Effect.Allocator
  import Data.String (String, string-length)
  import Algebra.Semigroup

  build :: Int -> List Int
  build n =
    if n <= 0 then Nil
    else Cons n (build (n - 1))

  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  check-two-strings :: List String -> Bool
  check-two-strings xs = case xs of
    Cons a (Cons b Nil) -> string-length a == 7 && string-length b == 7
    _ -> False

  main :: Int
  main =
    let evacuated = with-bump-allocator (\alloc ->
      let scratch = build 50 in
      let _ = sum-list scratch in
      let used = alloc-used-bytes alloc in
      if used > 0 then build 10 else Nil) in
    let strs = with-bump-allocator (\_alloc ->
      Cons ("hi-" <> "bump") (Cons ("ok-" <> "evac") Nil)) in
    if sum-list evacuated == 55 && check-two-strings strs then 42 else 1
"#,
        42,
        &[],
        true,
    );
}

#[test]
fn allocator_fixed_buffer_reset_and_exhaustion_are_leak_free() {
    run_expect(
        "allocator-fixed-buffer",
        r#"module Main where
  import Data.Result
  import Effect.Allocator

  build :: Int -> List Int
  build n =
    if n <= 0 then Nil
    else Cons n (build (n - 1))

  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  repeat-reset :: forall (r :: Region). Allocator r -> Int -> Int -> Int
  repeat-reset alloc n acc =
    if n <= 0 then acc
    else
      let xs = build 20 in
      let s = sum-list xs in
      let _ = alloc-reset alloc in
      repeat-reset alloc (n - 1) (acc + s)

  is-ok-total :: Result BudgetError Int -> Bool
  is-ok-total r = case r of
    Ok total -> total == 10500
    Err Exhausted -> False

  is-exhausted :: Result BudgetError Int -> Bool
  is-exhausted r = case r of
    Ok _ -> False
    Err Exhausted -> True

  main :: Int
  main =
    let ok-res = with-fixed-buffer-allocator 4096 (\alloc ->
      repeat-reset alloc 50 0) in
    let oom-res = with-fixed-buffer-allocator 256 (\_alloc ->
      sum-list (build 100)) in
    if is-ok-total ok-res && is-exhausted oom-res then 42 else 1
"#,
        42,
        &[],
        true,
    );
}

#[test]
fn allocator_pool_recycles_on_rc_drop_and_catches_exhaustion() {
    // High-churn recycling test: runs with CINCH_LEAK_CHECK=1 (and without
    // CINCH_RC_DEBUG=1, which intentionally quarantines freed blocks forever
    // and disables recycling). 100 * 15 Cons cells (~48 KB cumulative) must
    // recycle cleanly inside an 8 KiB FixedPool with zero leaks.
    let churn_src = r#"module Main where
  import Data.Result
  import Effect.Allocator

  build :: Int -> List Int
  build n =
    if n <= 0 then Nil
    else Cons n (build (n - 1))

  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  churn :: Int -> Int -> Int
  churn n acc =
    if n <= 0 then acc
    else
      let s = sum-list (build 15) in
      churn (n - 1) (acc + s)

  is-ok-sum :: Result BudgetError (List Int) -> Bool
  is-ok-sum r = case r of
    Ok xs -> sum-list xs == 15
    Err Exhausted -> False

  is-exhausted :: Result BudgetError Int -> Bool
  is-exhausted r = case r of
    Ok _ -> False
    Err Exhausted -> True

  main :: Int
  main =
    let ok-res = with-pool-allocator 8192 (\_alloc ->
      let total = churn 100 0 in
      if total == 12000 then build 5 else Nil) in
    let oom-res = with-pool-allocator 512 (\_alloc ->
      sum-list (build 100)) in
    if is-ok-sum ok-res && is-exhausted oom-res then 42 else 1
"#;
    let stderr = run_expect(
        "allocator-pool-recycle",
        churn_src,
        42,
        &[("CINCH_LEAK_CHECK", "1")],
        false,
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "allocator-pool-recycle: expected zero leaks; stderr:\n{stderr}"
    );

    // Also verify RC-debug header validation & OOM cleanup on FixedPool.
    run_expect(
        "allocator-pool-rc-debug",
        r#"module Main where
  import Data.Result
  import Effect.Allocator

  build :: Int -> List Int
  build n =
    if n <= 0 then Nil
    else Cons n (build (n - 1))

  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  is-ok-sum :: Result BudgetError (List Int) -> Bool
  is-ok-sum r = case r of
    Ok xs -> sum-list xs == 15
    Err Exhausted -> False

  is-exhausted :: Result BudgetError Int -> Bool
  is-exhausted r = case r of
    Ok _ -> False
    Err Exhausted -> True

  main :: Int
  main =
    let ok-res = with-pool-allocator 8192 (\_alloc -> build 5) in
    let oom-res = with-pool-allocator 512 (\_alloc -> sum-list (build 100)) in
    if is-ok-sum ok-res && is-exhausted oom-res then 42 else 1
"#,
        42,
        &[],
        true,
    );
}

#[test]
fn allocator_budget_global_raw_in_allocator_and_custom_are_leak_free() {
    run_expect(
        "allocator-budget-custom-dual",
        r#"module Main where
  import Data.Result
  import Data.Bytes (bytes-len)
  import Effect.Allocator

  build :: Int -> List Int
  build n =
    if n <= 0 then Nil
    else Cons n (build (n - 1))

  sum-list :: List Int -> Int
  sum-list xs = case xs of
    Nil -> 0
    Cons h t -> h + sum-list t

  is-exhausted :: Result BudgetError Int -> Bool
  is-exhausted r = case r of
    Ok _ -> False
    Err Exhausted -> True

  main :: Int
  main =
    let global-ok = with-global-allocator (\g ->
      let b = alloc-bytes g 32 in
      let raw = alloc-raw g 64 8 in
      let _ = free-raw g raw 64 8 in
      bytes-len b == 32 && raw > 0) in
    let dual-res = with-global-allocator (\outer ->
      with-bump-allocator (\scratch ->
        let tmp = build 30 in
        let _ = sum-list tmp in
        let out = in-allocator outer (\_ -> build 6) in
        let moved = evacuate outer (Cons (sum-list tmp) out) in
        if alloc-count scratch > 0 then moved else Nil)) in
    let budget-oom = with-budget-allocator 256 (\_b ->
      sum-list (build 100)) in
    let custom-list = with-global-allocator (\backing ->
      with-custom-allocator
        (\sz al -> alloc-raw backing sz al)
        (\ptr sz al -> free-raw backing ptr sz al)
        (\alloc ->
          let xs = build 8 in
          if alloc-count alloc > 0 then xs else Nil)) in
    if global-ok && sum-list dual-res == 486 && is-exhausted budget-oom && sum-list custom-list == 36
      then 42
      else 1
"#,
        42,
        &[],
        true,
    );
}

#[test]
fn allocator_capability_cannot_escape_its_rank2_region() {
    expect_check_err(
        "allocator-region-escape",
        r#"module Main where
  import Effect.Allocator

  main :: Int
  main =
    let leaked = with-bump-allocator (\alloc -> alloc) in
    let _ = alloc-count leaked in
    0
"#,
        &["escape", "region", "skolem", "cannot unify", "rigid"],
    );
}
