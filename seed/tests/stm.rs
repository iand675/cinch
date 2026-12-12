//! `Effect.Stm` end to end: what a transaction guarantees, observed from
//! programs.
//!
//! Each test compiles a real project that imports the modules under test
//! (`Effect.Stm` and the structures under it) from the base package, as
//! a consumer does. Every program is built with reference counting
//! twice, plainly and as an `rc_debug` build, and runs under
//! `CINCH_LEAK_CHECK=1`; the debug build also runs under
//! `CINCH_RC_DEBUG=1`, where a count operation on a freed block traps and
//! a freed cell reads as poison. A transaction replaces counted values
//! under concurrent readers, so "exits 0 with nothing leaked, in both
//! builds" is the claim that the cell's two rules hold
//! (`seed/runtime/src/stm.rs`), not a formality.
//!
//! The concurrent programs are sized so that the bug each one names shows
//! on every run when it is present, and they run several times because a
//! race that needs an unlucky schedule is still a race.

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;

mod common;
use common::drive_with_profile;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

fn project(tag: &str, src: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cinch_stm_{tag}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");
    std::fs::write(dir.join("Main.cinch"), src).expect("write source");
    dir
}

fn build(dir: &Path, debug: bool) -> PathBuf {
    let exe = dir.join(if debug { "prog_dbg" } else { "prog" });
    let profile = TargetProfile { reclaim: true, rc_debug: debug, ..TargetProfile::native() };
    drive_with_profile(Mode::Build, StageMode::Refresh, dir, "Main.cinch", Some(exe.clone()), &profile)
        .unwrap_or_else(|e| panic!("build failed: {e}"));
    exe
}

fn run(exe: &Path, debug: bool) -> Output {
    let mut cmd = Command::new(exe);
    cmd.env("CINCH_HEAP_LIMIT", "512M").env("CINCH_LEAK_CHECK", "1").env_remove("CINCH_ALLOC_STATS");
    if debug {
        cmd.env("CINCH_RC_DEBUG", "1");
    }
    cmd.output().expect("spawn program")
}

fn leaked(out: &Output) -> u64 {
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().find(|l| l.starts_with("cinch-leak:")).unwrap_or_else(|| panic!("no leak line: {err}"));
    line.split_whitespace()
        .find_map(|w| w.strip_prefix("leaked="))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no leaked= in {line}"))
}

/// Build `src` both ways and run each build `runs` times: every run
/// exits 0 with nothing leaked. A program reports which of its checks
/// failed through its exit code.
fn expect_clean(tag: &str, src: &str, runs: usize) {
    let dir = project(tag, src);
    for debug in [false, true] {
        let exe = build(&dir, debug);
        for i in 0..runs {
            let out = run(&exe, debug);
            assert_eq!(out.status.code(), Some(0), "{tag} (debug {debug}, run {i}): {out:?}");
            assert_eq!(leaked(&out), 0, "{tag} (debug {debug}, run {i}): {out:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `src` is refused by the checker with a message containing `needle`.
fn expect_refused(tag: &str, src: &str, needle: &str) {
    let dir = project(tag, src);
    match common::check(&dir, "Main.cinch") {
        Ok(()) => panic!("{tag}: accepted, expected a refusal containing {needle:?}"),
        Err(e) => assert!(e.contains(needle), "{tag}: refused with {e:?}, expected {needle:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// One transaction's reads see its own earlier writes, and what it wrote
/// is there afterwards: the exit code names the first step that was
/// wrong.
#[test]
fn a_transaction_reads_its_own_writes_and_commits_them() {
    expect_clean(
        "own_writes",
        r#"
import effect/stm
import data/list

step: (seq: StmSequencing) => TVar Nat -> TVar (List Nat) -> STM Nat
step n xs = do
  a <- tvar-read n
  _ <- tvar-write n (a + 1)
  b <- tvar-read n
  _ <- tvar-write n (b + 1)
  _ <- tvar-modify xs (\l -> Cons b l)
  l <- tvar-read xs
  old <- tvar-swap n 100
  pure (old + sum-list 0 l)

#[diverges]
main: [STM] Int
main =
  let n = tvar-new-io (40: Nat) in
  let xs = tvar-new-io [1, 2, 3] in
  let r = atomically (step n xs) in
  if r == 89 then
    (if tvar-read-io n == 100 then
      (if sum-list 0 (tvar-read-io xs) == 47 then 0 else 3)
     else 2)
  else 1
"#,
        1,
    );
}

/// `or-else` runs its second transaction only when the first would wait,
/// and nothing the first wrote survives; `retry` inside it does not block.
/// `tvar-state` threads a result out of the transition. `Data.Option`
/// exports an `or-else` of its own, so a module that wants both imports
/// one of them `hiding` it.
#[test]
fn or_else_discards_the_branch_that_would_wait() {
    expect_clean(
        "or_else",
        r#"
import effect/stm
import data/option hiding (or-else)
import category/alternative

spoil: (seq: StmSequencing) => TVar Nat -> STM Nat
spoil t = do
  _ <- tvar-write t 999
  retry

#[diverges]
main: [STM] Int
main =
  let t = tvar-new-io (7: Nat) in
  let a = atomically (or-else (spoil t) (tvar-read t)) in
  let b = atomically (or-else (tvar-read t) (spoil t)) in
  let c = atomically (spoil t <|> empty <|> stm-map (\x -> x + 1) (tvar-read t)) in
  let d = atomically (tvar-state t (\x -> (x * 3, x + 5))) in
  if a == 7 then
    (if b == 7 then
      (if c == 8 then
        (if d == 21 then (if tvar-read-io t == 12 then 0 else 5) else 4)
       else 3)
     else 2)
  else 1
"#,
        1,
    );
}

/// Four tasks add to one variable 20000 times each. A lost update (two
/// commits reading the same value) leaves the total short.
#[test]
fn concurrent_increments_are_not_lost() {
    expect_clean(
        "increments",
        r#"
import effect/stm
import data/machine

#[decreases(n)]
bump: forall r. TVar Nat -> I64 -> [STM, Cancel r] Result LoadError Nat
bump t n = if n < 1 then Ok 0 else case atomically-or-cancel (tvar-modify t (\x -> x + 1)) of
  Some _ -> bump t (wrapping-sub-i64 n 1)
  None -> Ok 0

#[diverges]
work: forall r. TVar Nat -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat, Nat, Nat)
work t = withScope $ \s -> do
  a <- spawn s (\() -> bump t 20000)
  b <- spawn s (\() -> bump t 20000)
  c <- spawn s (\() -> bump t 20000)
  d <- spawn s (\() -> bump t 20000)
  joinAllOrCancel s a b c d

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let t = tvar-new-io (0: Nat) in
  case work t of
    Ok _ -> if tvar-read-io t == 80000 then 0 else 1
    Err _ -> 2
"#,
        3,
    );
}

/// Three tasks move units between eight accounts while a fourth sums all
/// eight in one transaction, 20000 times. Every sum is the constant total:
/// a transaction that could observe one account after a transfer and
/// another before it would see a different one.
#[test]
fn a_transaction_sees_one_snapshot_of_many_variables() {
    expect_clean(
        "snapshot",
        r#"
import effect/stm
import data/machine

nth-or: List (TVar Nat) -> I64 -> TVar Nat -> TVar Nat
nth-or xs i d = case xs of
  Nil -> d
  Cons x rest -> if i == 0 then x else nth-or rest (wrapping-sub-i64 i 1) d

transfer: (seq: StmSequencing) => TVar Nat -> TVar Nat -> STM Unit
transfer src dst = do
  a <- tvar-read src
  if a == 0 then pure () else do
    _ <- tvar-write src (a - 1)
    tvar-modify dst (\b -> b + 1)

next: I64 -> I64
next s = bit-and-i64 (wrapping-add-i64 (wrapping-mul-i64 s 6364136223846793005) 1442695040888963407) 9223372036854775807

pick: I64 -> I64
pick s = bit-and-i64 (wrapping-shr-i64 s 33) 7

#[decreases(n)]
mover: forall r. List (TVar Nat) -> TVar Nat -> I64 -> I64 -> [STM, Cancel r] Result LoadError Nat
mover accts d n seed = if n < 1 then Ok 0 else
  let s1 = next seed in
  let s2 = next s1 in
  case atomically-or-cancel (transfer (nth-or accts (pick s1) d) (nth-or accts (pick s2) d)) of
    Some _ -> mover accts d (wrapping-sub-i64 n 1) s2
    None -> Ok 0

total: (seq: StmSequencing) => List (TVar Nat) -> STM Nat
total xs = case xs of
  Nil -> pure 0
  Cons x rest -> do
    a <- tvar-read x
    b <- total rest
    pure (a + b)

#[decreases(n)]
audit: forall r. List (TVar Nat) -> I64 -> Nat -> [STM, Cancel r] Result LoadError Nat
audit accts n bad = if n < 1 then Ok bad else
  case atomically-or-cancel (total accts) of
    Some t -> audit accts (wrapping-sub-i64 n 1) (if t == 800 then bad else bad + 1)
    None -> Ok bad

#[diverges]
work: forall r. List (TVar Nat) -> TVar Nat -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat, Nat, Nat)
work accts d = withScope $ \s -> do
  a <- spawn s (\() -> mover accts d 20000 1)
  b <- spawn s (\() -> mover accts d 20000 2)
  c <- spawn s (\() -> mover accts d 20000 3)
  w <- spawn s (\() -> audit accts 20000 0)
  joinAllOrCancel s a b c w

accounts: I64 -> [STM] List (TVar Nat)
accounts n = if n < 1 then Nil else Cons (tvar-new-io 100) (accounts (wrapping-sub-i64 n 1))

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let accts = accounts 8 in
  let d = tvar-new-io 0 in
  case work accts d of
    Ok p -> (case p of
      (_, _, _, bad) -> if bad == 0 then (case atomically-or-cancel (total accts) of
        Some t -> if t == 800 then 0 else 3
        None -> 4) else 1)
    Err _ -> 2
"#,
        3,
    );
}

/// A consumer waits in `retry` for a one-place slot to fill and a producer
/// waits for it to empty, 5000 times each way. A wake lost once would
/// leave both asleep and the test hung; an element delivered twice or
/// dropped changes the sum.
#[test]
fn retry_waits_until_a_commit_changes_what_it_read() {
    expect_clean(
        "handoff",
        r#"
import effect/stm
import effect/stm/tmvar
import data/machine

#[decreases(n)]
produce: forall r. TMVar Nat -> I64 -> Nat -> [STM, Cancel r] Result LoadError Nat
produce slot n x = if n < 1 then Ok 0 else case atomically-or-cancel (tmvar-put slot x) of
  Some _ -> produce slot (wrapping-sub-i64 n 1) (x + 1)
  None -> Ok 0

#[decreases(n)]
consume: forall r. TMVar Nat -> I64 -> Nat -> [STM, Cancel r] Result LoadError Nat
consume slot n acc = if n < 1 then Ok acc else
  case atomically-or-cancel (tmvar-take slot) of
    Some x -> consume slot (wrapping-sub-i64 n 1) (acc + x)
    None -> Ok acc

#[diverges]
work: forall r. TMVar Nat -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat)
work slot = withScope $ \s -> do
  a <- spawn s (\() -> consume slot 5000 0)
  b <- spawn s (\() -> produce slot 5000 1)
  joinAllOrCancel s a b

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let slot = tmvar-new-empty-io in
  case work slot of
    Ok p -> (case p of
      (total, _) -> if total == 12502500 then 0 else 1)
    Err _ -> 2
"#,
        3,
    );
}

/// A task waiting in `retry` for a variable nobody writes is asked to
/// cancel when its sibling fails. `atomically-or-cancel` returns `None`,
/// the task records that it did, and the join returns the sibling's
/// failure. Without the cancellation wake the join would never return.
#[test]
fn a_cancelled_task_stops_waiting_in_retry() {
    expect_clean(
        "cancel",
        r#"
import effect/stm

wait-for: (seq: StmSequencing) => TVar Nat -> STM Nat
wait-for t = do
  n <- tvar-read t
  if n == 0 then retry else pure n

#[diverges]
waiter: forall r. TVar Nat -> TVar Nat -> [STM, Cancel r] Result LoadError Nat
waiter t seen = case atomically-or-cancel (wait-for t) of
  Some n -> Ok n
  None -> case atomically-or-cancel (tvar-write seen 1) of
    Some _ -> Ok 0
    None -> Ok 0

#[diverges]
work: forall r. TVar Nat -> TVar Nat -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat)
work t seen = withScope $ \s -> do
  a <- spawn s (\() -> waiter t seen)
  b <- spawn s (\() -> case ioSleep 20 of
    _ -> Err (LoadError 2))
  joinAllOrCancel s a b

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let t = tvar-new-io (0: Nat) in
  let seen = tvar-new-io (0: Nat) in
  case work t seen of
    Ok _ -> 1
    Err e -> (case e of
      LoadError c -> if c == 2 then (if tvar-read-io seen == 1 then 0 else 3) else 2)
"#,
        3,
    );
}

/// A task waits in `atomically-or-cancel` for a value its sibling never
/// writes, while the sibling commits to the same variable in a loop, so
/// the waiter's attempts keep running again. A third task fails once the
/// writer has committed 100 times (it waits for that in a transaction, not
/// a sleep), which cancels the scope. The waiter must return `None` on a
/// retry, record that it did, and let the join return the failure; a
/// retry path without a cancellation check would keep it running.
#[test]
fn a_cancelled_task_stops_retrying_a_contended_transaction() {
    expect_clean(
        "cancel_contended",
        r#"
import effect/stm

wait-one: (seq: StmSequencing) => TVar Nat -> STM Nat
wait-one t = do
  n <- tvar-read t
  if n == 1 then pure n else retry

wait-past: (seq: StmSequencing) => TVar Nat -> Nat -> STM Nat
wait-past t k = do
  n <- tvar-read t
  if n >= k then pure n else retry

#[diverges]
waiter: forall r. TVar Nat -> TVar Nat -> [STM, Cancel r] Result LoadError Nat
waiter t seen = case atomically-or-cancel (wait-one t) of
  Some n -> Ok n
  None -> case atomically-or-cancel (tvar-write seen 1) of
    Some _ -> Ok 0
    None -> Ok 0

#[diverges]
writer: forall r. TVar Nat -> Nat -> [STM, Cancel r] Result LoadError Nat
writer t n = if pollCancel () then Ok n else case atomically-or-cancel (tvar-write t (n + 2)) of
  Some _ -> writer t (n + 2)
  None -> Ok n

#[diverges]
trigger: forall r. TVar Nat -> [STM, Cancel r] Result LoadError Nat
trigger t = case atomically-or-cancel (wait-past t 200) of
  _ -> Err (LoadError 2)

#[diverges]
work: forall r. TVar Nat -> TVar Nat -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat, Nat)
work t seen = withScope $ \s -> do
  a <- spawn s (\() -> waiter t seen)
  b <- spawn s (\() -> writer t 0)
  c <- spawn s (\() -> trigger t)
  joinAllOrCancel s a b c

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let t = tvar-new-io (0: Nat) in
  let seen = tvar-new-io (0: Nat) in
  case work t seen of
    Ok _ -> 1
    Err e -> (case e of
      LoadError c -> if c == 2 then (if tvar-read-io seen == 1 then 0 else 3) else 2)
"#,
        3,
    );
}

/// Two tasks keep replacing a list in a shared variable while two others
/// read it and sum it, 20000 times each. Every list sums to 100, so a
/// reader that got a list a writer had already released (a count taken
/// outside the pin), or a list that was never marked shared, fails the
/// sum, the leak check, or the debug build's freed-block trap.
#[test]
fn replaced_values_stay_alive_for_the_readers_that_hold_them() {
    expect_clean(
        "replace",
        r#"
import effect/stm
import data/machine
import data/list

fresh: I64 -> List Nat
fresh k = if bit-and-i64 k 1 == 0 then [10, 20, 30, 40] else [40, 30, 20, 5, 5]

#[decreases(n)]
writer: forall r. TVar (List Nat) -> I64 -> [STM, Cancel r] Result LoadError Nat
writer t n = if n < 1 then Ok 0 else case atomically-or-cancel (tvar-write t (fresh n)) of
  Some _ -> writer t (wrapping-sub-i64 n 1)
  None -> Ok 0

#[decreases(n)]
reader: forall r. TVar (List Nat) -> I64 -> Nat -> [STM, Cancel r] Result LoadError Nat
reader t n bad = if n < 1 then Ok bad else
  case atomically-or-cancel (tvar-read t) of
    Some xs -> reader t (wrapping-sub-i64 n 1) (if sum-list 0 xs == 100 then bad else bad + 1)
    None -> Ok bad

#[diverges]
work: forall r. TVar (List Nat) -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat, Nat, Nat)
work t = withScope $ \s -> do
  a <- spawn s (\() -> writer t 20000)
  b <- spawn s (\() -> writer t 20000)
  c <- spawn s (\() -> reader t 20000 0)
  d <- spawn s (\() -> reader t 20000 0)
  joinAllOrCancel s a b c d

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let t = tvar-new-io (fresh 0) in
  case work t of
    Ok p -> (case p of
      (_, _, bad1, bad2) -> if bad1 + bad2 == 0 then 0 else 1)
    Err _ -> 2
"#,
        3,
    );
}

/// One transaction creates a variable, stores it in a shared variable and
/// writes to the new variable as well. The second write's value must be
/// marked shared although its variable was private when the commit began;
/// another task then reads through the shared variable while the first
/// keeps replacing the inner value.
#[test]
fn a_variable_published_and_written_in_one_transaction_is_shared_whole() {
    expect_clean(
        "publish",
        r#"
import effect/stm
import data/machine
import data/list

renew: (seq: StmSequencing) => TVar (TVar (List Nat)) -> I64 -> STM Unit
renew outer k = do
  inner <- tvar-new [1]
  _ <- tvar-write outer inner
  tvar-write inner (if bit-and-i64 k 1 == 0 then [50, 50] else [25, 25, 50])

peek: (seq: StmSequencing) => TVar (TVar (List Nat)) -> STM Nat
peek outer = do
  inner <- tvar-read outer
  xs <- tvar-read inner
  pure (sum-list 0 xs)

#[decreases(n)]
writer: forall r. TVar (TVar (List Nat)) -> I64 -> [STM, Cancel r] Result LoadError Nat
writer outer n = if n < 1 then Ok 0 else case atomically-or-cancel (renew outer n) of
  Some _ -> writer outer (wrapping-sub-i64 n 1)
  None -> Ok 0

#[decreases(n)]
reader: forall r. TVar (TVar (List Nat)) -> I64 -> Nat -> [STM, Cancel r] Result LoadError Nat
reader outer n bad = if n < 1 then Ok bad else
  case atomically-or-cancel (peek outer) of
    Some s -> reader outer (wrapping-sub-i64 n 1) (if s == 100 then bad else bad + 1)
    None -> Ok bad

#[diverges]
work: forall r. TVar (TVar (List Nat)) -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat, Nat)
work outer = withScope $ \s -> do
  a <- spawn s (\() -> writer outer 10000)
  b <- spawn s (\() -> reader outer 10000 0)
  c <- spawn s (\() -> reader outer 10000 0)
  joinAllOrCancel s a b c

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let outer = tvar-new-io (tvar-new-io [100]) in
  case work outer of
    Ok p -> (case p of
      (_, bad1, bad2) -> if bad1 + bad2 == 0 then 0 else 1)
    Err _ -> 2
"#,
        3,
    );
}

/// The publish walk marks one level of a created-and-stored chain per
/// sweep, so a three-deep chain needs three marking passes plus the
/// settling pass: the `n + 1` bound `publish-all` is written with. A
/// commit that stopped a pass early would install a value that was still
/// private (or release one still reachable), which the readers, the leak
/// check and the debug build's freed-block trap would all catch.
#[test]
fn a_three_deep_created_chain_is_published_whole() {
    expect_clean(
        "publish_chain",
        r#"
import effect/stm
import data/machine
import data/list

-- Three nested levels created in one transaction, each stored into the
-- level above it in the reverse of the order the publish pass walks
-- (deepest first, then its parent, then the outer variable), so one
-- sweep marks one level and the walk needs three marking passes plus
-- the settling pass.
chain: (seq: StmSequencing) => TVar (TVar (TVar (List Nat))) -> STM Unit
chain outer = do
  deep <- tvar-new [7, 7]
  mid <- tvar-new deep
  _ <- tvar-write outer mid
  _ <- tvar-write mid deep
  tvar-write deep [11]

peek: (seq: StmSequencing) => TVar (TVar (TVar (List Nat))) -> STM Nat
peek outer = do
  mid <- tvar-read outer
  deep <- tvar-read mid
  xs <- tvar-read deep
  pure (sum-list 0 xs)

#[decreases(n)]
writer: forall r. TVar (TVar (TVar (List Nat))) -> I64 -> [STM, Cancel r] Result LoadError Nat
writer outer n = if n < 1 then Ok 0 else case atomically-or-cancel (chain outer) of
  Some _ -> writer outer (wrapping-sub-i64 n 1)
  None -> Ok 0

#[decreases(n)]
reader: forall r. TVar (TVar (TVar (List Nat))) -> I64 -> Nat -> [STM, Cancel r] Result LoadError Nat
reader outer n bad = if n < 1 then Ok bad else
  case atomically-or-cancel (peek outer) of
    Some s -> reader outer (wrapping-sub-i64 n 1) (if s == 11 then bad else bad + 1)
    None -> Ok bad

#[diverges]
work: forall r. TVar (TVar (TVar (List Nat))) -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat, Nat)
work outer = withScope $ \s -> do
  a <- spawn s (\() -> writer outer 20000)
  b <- spawn s (\() -> reader outer 20000 0)
  c <- spawn s (\() -> reader outer 20000 0)
  joinAllOrCancel s a b c

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let outer = tvar-new-io (tvar-new-io (tvar-new-io [11])) in
  case work outer of
    Ok p -> (case p of
      (_, bad1, bad2) -> if bad1 + bad2 == 0 then (case atomically-or-cancel (peek outer) of
        Some s -> if s == 11 then 0 else 3
        None -> 4) else 1)
    Err _ -> 2
"#,
        3,
    );
}

/// A bounded queue of capacity 4 between one producer and two consumers:
/// every element arrives exactly once (the sum), in order per consumer is
/// not claimed, and the producer never finds more than the capacity
/// queued (a write that got past the bound would show in `peak`).
#[test]
fn a_bounded_queue_delivers_each_element_once_within_its_capacity() {
    expect_clean(
        "tbqueue",
        r#"
import effect/stm
import effect/stm/tbqueue
import data/machine

push: (seq: StmSequencing) => TBQueue Nat -> TVar U64 -> Nat -> STM Unit
push q peak x = do
  _ <- tbqueue-write q x
  n <- tbqueue-length q
  m <- tvar-read peak
  if m < n then tvar-write peak n else pure ()

#[decreases(n)]
produce: forall r. TBQueue Nat -> TVar U64 -> I64 -> Nat -> [STM, Cancel r] Result LoadError Nat
produce q peak n x = if n < 1 then Ok 0 else case atomically-or-cancel (push q peak x) of
  Some _ -> produce q peak (wrapping-sub-i64 n 1) (x + 1)
  None -> Ok 0

#[decreases(n)]
consume: forall r. TBQueue Nat -> I64 -> Nat -> [STM, Cancel r] Result LoadError Nat
consume q n acc = if n < 1 then Ok acc else
  case atomically-or-cancel (tbqueue-read q) of
    Some x -> consume q (wrapping-sub-i64 n 1) (acc + x)
    None -> Ok acc

#[diverges]
work: forall r. TBQueue Nat -> TVar U64 -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat, Nat)
work q peak = withScope $ \s -> do
  a <- spawn s (\() -> consume q 2000 0)
  b <- spawn s (\() -> consume q 2000 0)
  c <- spawn s (\() -> produce q peak 4000 1)
  joinAllOrCancel s a b c

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let q = tbqueue-new-io 4 in
  let peak = tvar-new-io (0: U64) in
  case work q peak of
    Ok p -> (case p of
      (x, y, _) ->
        if x + y == 8002000 then
          (if tvar-read-io peak <= 4 then
            (case atomically-or-cancel (tbqueue-is-empty q) of
              Some e -> if e then 0 else 4
              None -> 5)
           else 3)
        else 1)
    Err _ -> 2
"#,
        3,
    );
}

/// The unbounded queue keeps arrival order across the point where the
/// front list runs dry and the back list is reversed into it, `unget`
/// puts an element back at the front, and `flush` answers the rest in
/// order.
#[test]
fn a_queue_is_first_in_first_out_across_its_two_lists() {
    expect_clean(
        "tqueue",
        r#"
import effect/stm
import effect/stm/tqueue
import data/list

script: (seq: StmSequencing) => TQueue Nat -> STM Nat
script q = do
  _ <- tqueue-write q 1
  _ <- tqueue-write q 2
  _ <- tqueue-write q 3
  a <- tqueue-read q
  _ <- tqueue-write q 4
  b <- tqueue-read q
  c <- tqueue-peek q
  _ <- tqueue-unget q 9
  d <- tqueue-read q
  rest <- tqueue-flush q
  gone <- tqueue-is-empty q
  pure (if gone then a * 10000 + b * 1000 + c * 100 + d * 10 + (if ordered rest then 2 else 0) else 0)

ordered: List Nat -> Bool
ordered xs = case xs of
  Cons 3 (Cons 4 Nil) -> True
  _ -> False

#[diverges]
main: [STM] Int
main =
  let q = atomically (tqueue-new: STM (TQueue Nat)) in
  let r = atomically (script q) in
  let again = atomically (stm-then (tqueue-write q 3) (stm-then (tqueue-write q 4) (tqueue-flush q))) in
  if r == 12392 then (if ordered again then 0 else 2) else 1
"#,
        1,
    );
}

/// `tqueue-new-io` answers a fresh, empty queue. It is a nullary
/// `[STM] TQueue a` value, so every use of it runs the computation
/// again and allocates new cells: a program that needs one queue must
/// bind it once (or build it in a transaction, as the FIFO test does).
/// This test uses it exactly once, which is what the type supports.
#[test]
fn tqueue_new_io_answers_one_fresh_empty_queue_per_use() {
    expect_clean(
        "tqueue_new_io",
        r#"
import effect/stm
import effect/stm/tqueue
import data/list

#[diverges]
main: [STM] Int
main =
  let q = tqueue-new-io in
  let e = atomically (tqueue-is-empty q) in
  if e then 0 else 1
"#,
        1,
    );
}

/// A semaphore of two permits around a section four tasks enter 2000
/// times each: the number inside never exceeds two, and every permit is
/// back at the end.
#[test]
fn a_semaphore_admits_no_more_than_its_permits() {
    expect_clean(
        "tsem",
        r#"
import effect/stm
import effect/stm/tsem
import data/machine

enter: (seq: StmSequencing) => TSem -> TVar Nat -> TVar Nat -> STM Unit
enter sem inside peak = do
  _ <- tsem-wait sem
  n <- tvar-read inside
  _ <- tvar-write inside (n + 1)
  m <- tvar-read peak
  if m < n + 1 then tvar-write peak (n + 1) else pure ()

leave: (seq: StmSequencing) => TSem -> TVar Nat -> STM Unit
leave sem inside = do
  n <- tvar-read inside
  _ <- (if 0 < n then tvar-write inside (n - 1) else pure ())
  tsem-signal sem

#[decreases(n)]
visit: forall r. TSem -> TVar Nat -> TVar Nat -> I64 -> [STM, Cancel r] Result LoadError Nat
visit sem inside peak n = if n < 1 then Ok 0 else
  case atomically-or-cancel (enter sem inside peak) of
    Some _ -> case atomically-or-cancel (leave sem inside) of
      Some _ -> visit sem inside peak (wrapping-sub-i64 n 1)
      None -> Ok 0
    None -> Ok 0

#[diverges]
work: forall r. TSem -> TVar Nat -> TVar Nat -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat, Nat, Nat)
work sem inside peak = withScope $ \s -> do
  a <- spawn s (\() -> visit sem inside peak 2000)
  b <- spawn s (\() -> visit sem inside peak 2000)
  c <- spawn s (\() -> visit sem inside peak 2000)
  d <- spawn s (\() -> visit sem inside peak 2000)
  joinAllOrCancel s a b c d

#[diverges]
main: [Async r, IO r, Cancel r, STM] Int
main = let sem = tsem-new-io 2 in
  let inside = tvar-new-io (0: Nat) in
  let peak = tvar-new-io (0: Nat) in
  case work sem inside peak of
    Ok _ ->
      if tvar-read-io peak <= 2 then
        (case atomically-or-cancel (tsem-available sem) of
          Some a -> if a == 2 then (if tvar-read-io inside == 0 then 0 else 4) else 3
          None -> 5)
      else 1
    Err _ -> 2
"#,
        3,
    );
}

/// A transaction is built from pure functions: a continuation that writes
/// to stdout has an effect row, and `stm-bind` takes none.
#[test]
fn io_inside_a_transaction_is_refused() {
    expect_refused(
        "io",
        r#"
import effect/stm

loud: forall r. TVar Nat -> STM Nat
loud t = stm-bind (tvar-read t) (\n -> case ioWrite (bytes-new 1) of
  _ -> stm-pure n)

main: Int
main = 0
"#,
        "effect rows do not match",
    );
}

/// A `do` block's continuations run once per attempt, so a value that
/// must be used exactly once cannot be captured by one.
#[test]
fn a_linear_value_cannot_cross_a_transaction_step() {
    expect_refused(
        "linear",
        r#"
import effect/stm

bad: (seq: StmSequencing) => TVar Nat -> Bytes %1 -> STM Nat
bad t b = do
  a <- tvar-read t
  pure (a + bytes-len b)

main: Int
main = 0
"#,
        "multiplicity %1",
    );
}

/// A variable is reached from every task that holds it, so sharing one
/// shares its value: a variable of a mutable buffer cannot be captured by
/// two tasks.
#[test]
fn a_variable_of_an_unshareable_value_cannot_cross_into_two_tasks() {
    expect_refused(
        "unshareable",
        r#"
import effect/stm

#[diverges]
size: forall r. TVar Bytes -> [STM, Cancel r] Result LoadError Nat
size t = case atomically-or-cancel (tvar-read t) of
  Some b -> Ok (bytes-len b)
  None -> Ok 0

#[diverges]
work: forall r. TVar Bytes -> [Async r, IO r, Cancel r, STM] Result LoadError (Nat, Nat)
work t = withScope $ \s -> do
  a <- spawn s (\() -> size t)
  b <- spawn s (\() -> size t)
  joinAllOrCancel s a b

main: Int
main = 0
"#,
        "shareable evidence",
    );
}
