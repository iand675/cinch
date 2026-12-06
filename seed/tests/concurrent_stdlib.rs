//! End-to-end tests for Phase C1 pure-Cinch concurrent stdlib modules:
//!   - `Algebra.Semilattice` (`Semilattice`, `is-at-least`, `All`, `Any`)
//!   - `Data.Concurrent.OnceCell.Kernel` (`by bv_decide` proofs + negative mutation test)
//!   - `Data.Concurrent.OnceCell` (4-fiber single-compute deduplication)
//!   - `Data.Concurrent.HashMap` (4-fiber concurrent insert/lookup/delete/size)
//!   - `Data.Concurrent.Interner` (4-fiber concurrent interning & bijective resolve)
//!   - `Effect.Stm.TMap` (atomic multi-key transfer + `tmap-await-key` retry wakeup)

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;

mod common;
use common::drive_with_profile;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn project(tag: &str, src: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_concurrent_stdlib_{tag}_{}_{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");
    std::fs::write(dir.join("Main.cinch"), src).expect("write source");
    dir
}

fn build(dir: &Path, debug: bool) -> PathBuf {
    let exe = dir.join(if debug { "prog_dbg" } else { "prog" });
    let profile = TargetProfile {
        reclaim: true,
        rc_debug: debug,
        ..TargetProfile::native()
    };
    drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        dir,
        "Main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .unwrap_or_else(|e| panic!("build failed: {e}"));
    exe
}

fn run(exe: &Path, debug: bool, threads: usize) -> Output {
    let mut cmd = Command::new(exe);
    cmd.env("CINCH_HEAP_LIMIT", "512M")
        .env("CINCH_LEAK_CHECK", "1")
        .env_remove("CINCH_ALLOC_STATS")
        .env("CINCH_THREADS", threads.to_string());
    if debug {
        cmd.env("CINCH_RC_DEBUG", "1");
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn program");
    let start = Instant::now();
    while child.try_wait().expect("poll program").is_none() {
        if start.elapsed() > Duration::from_secs(30) {
            child.kill().expect("kill hung program");
            panic!("program timed out: {:?}", child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().expect("program output")
}

fn check_ok(tag: &str, src: &str, threads: usize) {
    let dir = project(tag, src);
    let exe = build(&dir, true);
    let out = run(&exe, true, threads);
    assert!(
        out.status.success(),
        "{tag} failed (status {:?}):\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn semilattice_laws_and_is_at_least_work_for_all_and_any() {
    check_ok(
        "semilattice",
        r#"
module Main where
  import Algebra.Semigroup
  import Algebra.Monoid
  import Algebra.Semilattice
  import Data.Bool

  main :: Unit -> Int
  main u =
    let a = is-at-least (Any False) (Any True) in
    let b = is-at-least (Any True) (Any False) in
    let c = is-at-least (All True) (All False) in
    let d = is-at-least (All False) (All True) in
    if a && (not b) && c && (not d) then 0 else 1
"#,
        1,
    );
}

#[test]
fn once_cell_kernel_negative_mutation_fails_bv_decide() {
    // Mutate `once-kernel-step` so `once-ready` regresses to `once-empty` on claim.
    // The `by bv_decide` proof must refuse compilation immediately.
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine

  once-empty :: U64
  once-empty = 0

  once-computing :: U64
  once-computing = 1

  once-ready :: U64
  once-ready = 2

  once-evt-claim :: U8
  once-evt-claim = 0

  once-broken-step :: U64 -> U8 -> U64
  once-broken-step state evt =
    if eq-u8 evt once-evt-claim then
      if eq-u64 state once-ready then once-empty else once-computing
    else state

  proof broken-ready-absorbing ::
    (evt :: U8) ->
    Eq (once-broken-step once-ready evt) once-ready
  proof broken-ready-absorbing evt = by bv_decide

  main :: Unit -> Int
  main u = 0
"#;
    let dir = project("once_kernel_neg", src);
    let profile = TargetProfile::native();
    let res = drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &profile,
    );
    assert!(
        res.is_err(),
        "mutated OnceCell kernel guard must fail by bv_decide compilation"
    );
}

#[test]
fn once_cell_deduplicates_concurrent_initializers_across_four_fibers() {
    check_ok(
        "once_cell_concurrent",
        r#"
module Main where
  import Data.Concurrent.OnceCell
  import Effect.Concurrent
  import Effect.Concurrent.Atomic
  import Data.Result

  worker :: OnceCell Nat -> AtomicU64 -> Unit ->{MVar, Diverge} Nat
  worker cell calls u =
    once-cell-get-or-init cell (\() ->
      let _ = atomic-u64-fetch-add calls 1 SeqCst in
      42)

  run-all :: forall r. using (io :: Io r) => OnceCell Nat -> AtomicU64 ->{Async r, Cancel r, Diverge, MVar} Result LoadError (Nat, Nat, Nat, Nat)
  run-all cell calls = withScope $ \s -> do
    a <- spawn s (\() -> Ok (worker cell calls ()))
    b <- spawn s (\() -> Ok (worker cell calls ()))
    c <- spawn s (\() -> Ok (worker cell calls ()))
    d <- spawn s (\() -> Ok (worker cell calls ()))
    joinAllOrCancel s a b c d

  main :: Unit ->{Async r, Cancel r, Diverge, MVar} Int
  main u = with (io = newIO ()) in
    let cell = once-cell-new () in
    let calls = atomic-u64-new 0 in
    case run-all cell calls of
      Err _ -> 1
      Ok (r1, r2, r3, r4) ->
        let count = atomic-u64-load calls SeqCst in
        if r1 == 42 && r2 == 42 && r3 == 42 && r4 == 42 && count == 1 && once-cell-is-initialized cell then 0 else 2
"#,
        4,
    );
}

#[test]
fn concurrent_hashmap_handles_four_fiber_disjoint_inserts_and_deletes() {
    check_ok(
        "concurrent_hashmap",
        r#"
module Main where
  import Data.Concurrent.HashMap
  import Effect.Concurrent
  import Data.Result
  import Data.Option

  insert-range :: ConcurrentHashMap Nat Nat -> Nat -> Nat ->{MVar, Diverge} Nat
  insert-range m cur end =
    if cur >= end then 0
    else
      let _ = cmap-insert m cur (cur * 3) in
      insert-range m (cur + 1) end

  verify-range :: ConcurrentHashMap Nat Nat -> Nat -> Nat ->{MVar, Diverge} Bool
  verify-range m cur end =
    if cur >= end then True
    else case cmap-get m cur of
      Some v -> if v == cur * 3 then verify-range m (cur + 1) end else False
      None -> False

  run-writers :: forall r. using (io :: Io r) => ConcurrentHashMap Nat Nat ->{Async r, Cancel r, Diverge, MVar} Result LoadError (Nat, Nat, Nat, Nat)
  run-writers m = withScope $ \s -> do
    a <- spawn s (\() -> Ok (insert-range m 0 50))
    b <- spawn s (\() -> Ok (insert-range m 50 100))
    c <- spawn s (\() -> Ok (insert-range m 100 150))
    d <- spawn s (\() -> Ok (insert-range m 150 200))
    joinAllOrCancel s a b c d

  main :: Unit ->{Async r, Cancel r, Diverge, MVar} Int
  main u = with (io = newIO ()) in
    let m = cmap-new () in
    case run-writers m of
      Err _ -> 1
      Ok _ ->
        let sz = cmap-size m in
        let ok = verify-range m 0 200 in
        let removed = cmap-remove m 42 in
        let sz2 = cmap-size m in
        case removed of
          Some 126 -> if sz == 200 && ok && sz2 == 199 then 0 else 2
          _ -> 3
"#,
        4,
    );
}

#[test]
fn concurrent_interner_converges_on_canonical_ids_across_four_fibers() {
    check_ok(
        "concurrent_interner",
        r#"
module Main where
  import Data.Concurrent.Interner
  import Effect.Concurrent
  import Data.Result
  import Data.Option

  intern-many :: ConcurrentInterner String ->{MVar, Diverge} (Nat, Nat)
  intern-many it =
    let id1 = interner-intern it "Cinch.Core.Syntax" in
    let id2 = interner-intern it "Cinch.Infer.Expr" in
    (id1, id2)

  run-all :: forall r. using (io :: Io r) => ConcurrentInterner String ->{Async r, Cancel r, Diverge, MVar} Result LoadError ((Nat, Nat), (Nat, Nat), (Nat, Nat), (Nat, Nat))
  run-all it = withScope $ \s -> do
    a <- spawn s (\() -> Ok (intern-many it))
    b <- spawn s (\() -> Ok (intern-many it))
    c <- spawn s (\() -> Ok (intern-many it))
    d <- spawn s (\() -> Ok (intern-many it))
    joinAllOrCancel s a b c d

  main :: Unit ->{Async r, Cancel r, Diverge, MVar} Int
  main u = with (io = newIO ()) in
    let it = interner-new () in
    case run-all it of
      Err _ -> 1
      Ok ((a1, a2), (b1, b2), (c1, c2), (d1, d2)) ->
        if a1 == b1 && b1 == c1 && c1 == d1 && a2 == b2 && b2 == c2 && c2 == d2 && a1 /= a2 && interner-len it == 2 then
          case (interner-resolve it a1, interner-resolve it a2) of
            (Some s1, Some s2) -> if s1 == "Cinch.Core.Syntax" && s2 == "Cinch.Infer.Expr" then 0 else 3
            _ -> 4
        else 2
"#,
        4,
    );
}

#[test]
fn stm_tmap_supports_atomic_transfers_and_retry_await_key() {
    check_ok(
        "stm_tmap",
        r#"
module Main where
  import Effect.Stm
  import Effect.Stm.TMap
  import Effect.Concurrent
  import Data.Result
  import Data.Option (Option, Some, None)

  transfer :: TMap String Nat -> String -> String -> Nat -> STM Unit
  transfer m src-key dst-key amt =
    stm-bind (tmap-lookup m src-key) (\src ->
      case src of
        None -> retry
        Some bal ->
          if bal < amt then retry
          else stm-bind (tmap-insert m src-key (saturating-sub bal amt)) (\_ ->
            stm-bind (tmap-modify m dst-key (\cur -> case cur of None -> Some amt; Some v -> Some (v + amt))) (\_ ->
              stm-pure ())))

  run-pair :: forall r. using (io :: Io r) => TMap String Nat ->{Async r, Cancel r, Diverge, STM} Result LoadError (Nat, Nat)
  run-pair m = withScope $ \s -> do
    waiter <- spawn s (\() -> Ok (atomically (tmap-await-key m "bob")))
    sender <- spawn s (\() ->
      let _ = atomically (transfer m "alice" "bob" 40) in
      Ok 1)
    joinAllOrCancel s waiter sender

  main :: Unit ->{Async r, Cancel r, Diverge, STM} Int
  main u = with (io = newIO ()) in
    let m = tmap-new-io () in
    let _ = atomically (tmap-insert m "alice" 100) in
    case run-pair m of
      Err _ -> 1
      Ok (bob-val, _) ->
        let alice-val = atomically (tmap-lookup m "alice") in
        let sz = atomically (tmap-size m) in
        case alice-val of
          Some 60 -> if bob-val == 40 && sz == 2 then 0 else 2
          _ -> 3
"#,
        4,
    );
}

#[test]
fn concurrent_lru_evicts_least_recently_used_entry() {
    check_ok(
        "concurrent_lru",
        r#"
module Main where
  import Data.Concurrent.Lru
  import Data.Option

  main :: Unit ->{MVar, Diverge} Int
  main u =
    let cache = lru-new 2 in
    let _ = lru-insert cache "a" 1 in
    let _ = lru-insert cache "b" 2 in
    -- Touch "a" so "b" becomes least-recently-used.
    let hit-a = lru-get cache "a" in
    let _ = lru-insert cache "c" 3 in
    let sz = lru-size cache in
    case (hit-a, lru-get cache "a", lru-get cache "b", lru-get cache "c") of
      (Some 1, Some 1, None, Some 3) -> if sz == 2 then 0 else 2
      _ -> 3
"#,
        4,
    );
}

#[test]
fn par_map_scope_supports_stm_and_preserves_order() {
    check_ok(
        "par_map_scope_stm",
        r#"
module Main where
  import Effect.Concurrent
  import Effect.Stm
  import Effect.Stm.TMap
  import Data.List
  import Data.Result

  mk-tasks :: TMap Nat Nat -> Nat -> Nat -> List (Unit ->{Diverge, STM} Result LoadError Nat)
  mk-tasks tbl cur end =
    if cur >= end then Nil
    else Cons (\() ->
      let _ = atomically (tmap-insert tbl cur (cur * 2)) in
      Ok (cur * 2)) (mk-tasks tbl (cur + 1) end)

  check-doubled :: Nat -> List Nat -> Bool
  check-doubled cur xs = case xs of
    Nil -> cur == 32
    Cons y rest -> if y == cur * 2 then check-doubled (cur + 1) rest else False

  run-par :: forall r. using (io :: Io r) => TMap Nat Nat ->{Async r, Cancel r, Diverge, STM} Result LoadError (List Nat)
  run-par tbl = par-map-scope (mk-tasks tbl 0 32)

  main :: Unit ->{Async r, Cancel r, Diverge, STM} Int
  main u = with (io = newIO ()) in
    let tbl = tmap-new-io () in
    case run-par tbl of
      Err _ -> 1
      Ok ys ->
        let sz = atomically (tmap-size tbl) in
        if sz == 32 && check-doubled 0 ys then 0 else 2
"#,
        4,
    );
}

#[test]
fn unified_atomic_data_family_supports_i64_u64_bool_and_update() {
    check_ok(
        "unified_atomic_family",
        r#"
module Main where
  import Effect.Concurrent
  import Effect.Concurrent.Atomic
  import Data.Machine (wrapping-add-i64)
  import Data.Result

  main :: Unit ->{Async r, Cancel r, Diverge, MVar} Int
  main u = with (io = newIO ()) in
    let counter = atomic-new (0 :: U64) in
    let flag = atomic-new False in
    let signed = atomic-new (10 :: I64) in
    case par-both-scope
      (\() ->
        let _ = atomic-fetch-add counter (5 :: U64) SeqCst in
        let _ = atomic-update signed (\x -> wrapping-add-i64 x (7 :: I64)) in
        Ok (atomic-fetch-or flag True SeqCst))
      (\() ->
        let _ = atomic-fetch-add counter (3 :: U64) SeqCst in
        let _ = atomic-update signed (\x -> wrapping-add-i64 x (3 :: I64)) in
        Ok (atomic-load flag SeqCst)) of
      Err _ -> 1
      Ok _ ->
        let c = atomic-load counter SeqCst in
        let s = atomic-load signed SeqCst in
        let f = atomic-load flag SeqCst in
        if c == (8 :: U64) && s == (20 :: I64) && f then 0 else 2
"#,
        4,
    );
}

#[test]
fn det_lvar_stdlib_and_conflict_refusals_work_across_worker_counts() {
    let src = r#"
module Main where
  import Algebra.Monoid
  import Algebra.Semilattice
  import Data.Det.Promise
  import Data.Det.MemoMap
  import Data.Det.GrowMap
  import Data.Det.GrowSet
  import Data.Det.GrowCounter
  import Data.Det.LatticeCell
  import Data.Option
  import Data.Result
  import Effect.Det

  main :: Unit ->{Async r, Cancel r, Diverge, MVar} Int
  main u = with (io = newIO ()) in
    -- 1. Promise: fulfill + await + idempotent fulfill + DetConflict refusal
    let p = promise-new () in
    case det-par-both
      (\() ->
        case promise-fulfill p 77 of
          Err e -> Err e
          Ok _ -> promise-fulfill p 77)
      (\() -> Ok (promise-await p)) of
      Err _ -> 1
      Ok (_, got) ->
        if got /= 77 then 2
        else case promise-fulfill p 99 of
          Ok _ -> 3
          Err (DetConflict _) ->
            -- 2. MemoMap: concurrent deduplicated compute
            let mm = memo-map-new () in
            case det-par-both
              (\() -> Ok (memo-map-get-or-compute mm "k" (\() -> 123)))
              (\() -> Ok (memo-map-get-or-compute mm "k" (\() -> 123))) of
              Err _ -> 4
              Ok (v1, v2) ->
                if v1 /= 123 || v2 /= 123 || memo-map-size mm /= 1 then 5
                else
                  -- 3. GrowMap + GrowSet + GrowCounter + FreezeConflict refusal
                  let gm = grow-map-new () in
                  let gs = grow-set-new () in
                  let gc = grow-counter-new () in
                  case det-par-both
                    (\() ->
                      case grow-map-insert gm "a" 1 of
                        Err e -> Err e
                        Ok _ -> case grow-set-insert gs "x" of
                          Err e -> Err e
                          Ok _ -> grow-counter-add gc (10 :: U64))
                    (\() ->
                      case grow-map-insert gm "b" 2 of
                        Err e -> Err e
                        Ok _ -> case grow-set-insert gs "y" of
                          Err e -> Err e
                          Ok _ -> grow-counter-add gc (15 :: U64)) of
                    Err _ -> 6
                    Ok _ ->
                      let _ = grow-counter-await-at-least gc (25 :: U64) in
                      let total = grow-counter-freeze gc in
                      let _ = grow-map-freeze gm in
                      let _ = grow-set-freeze gs in
                      case grow-counter-add gc (1 :: U64) of
                        Ok _ -> 7
                        Err (DetFreezeConflict _) ->
                          -- 4. LatticeCell over Any semilattice
                          let lc = lattice-new () in
                          case det-par-both
                            (\() -> lattice-put lc (Any False))
                            (\() -> lattice-put lc (Any True)) of
                            Err _ -> 8
                            Ok _ ->
                              let res = lattice-freeze lc in
                              if total == (25 :: U64) && grow-map-size gm == 2 && grow-set-size gs == 2 && res == Any True then 0 else 9
                        Err _ -> 10
          Err _ -> 11
"#;
    // Confluence check: identical result with 1 worker and 4 workers.
    check_ok("det_lvar_1", src, 1);
    check_ok("det_lvar_4", src, 4);
}

