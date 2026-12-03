//! End-to-end tests for bounded channels (`Effect.Channel`), atomic
//! multi-channel `select`, and structured task `race` combinators, including
//! reference-count debugging (`CINCH_RC_DEBUG=1`) and leak checks
//! (`CINCH_LEAK_CHECK=1`) across `CINCH_THREADS=1` and `CINCH_THREADS=4`.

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
    let dir = std::env::temp_dir().join(format!("cinch_chan_{tag}_{}_{n}", std::process::id()));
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
            child.kill().expect("kill hung Channel program");
            panic!("Channel program timed out: {:?}", child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().expect("program output")
}

fn leaked(out: &Output) -> u64 {
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err
        .lines()
        .find(|l| l.starts_with("cinch-leak:"))
        .unwrap_or_else(|| panic!("no leak line: {err}"));
    line.split_whitespace()
        .find_map(|w| w.strip_prefix("leaked="))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no leaked= in {line}"))
}

fn expect_clean(tag: &str, src: &str, runs: usize) {
    let dir = project(tag, src);
    for debug in [false, true] {
        let exe = build(&dir, debug);
        for threads in [1, 4] {
            for i in 0..runs {
                let out = run(&exe, debug, threads);
                assert_eq!(
                    out.status.code(),
                    Some(0),
                    "{tag} (debug {debug}, threads {threads}, run {i}): {out:?}"
                );
                assert_eq!(
                    leaked(&out),
                    0,
                    "{tag} (debug {debug}, threads {threads}, run {i}): {out:?}"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn expect_refused(tag: &str, src: &str, needle: &str) {
    let dir = project(tag, src);
    match common::check(&dir, "Main.cinch") {
        Ok(()) => panic!("{tag}: accepted, expected a refusal containing {needle:?}"),
        Err(e) => assert!(
            e.contains(needle),
            "{tag}: refused with {e:?}, expected {needle:?}"
        ),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Bounded channel core operations, FIFO ordering, backpressure, closure
// ---------------------------------------------------------------------------

#[test]
fn channel_bounded_fifo_try_ops_split_endpoints_and_closure_draining() {
    expect_clean(
        "channel_basic",
        r#"
module Main where
  import Effect.Channel
  import Data.List

  main :: Unit ->{Channel, Diverge} Int
  main u = do
    ch <- channel-new (2 :: Nat)
    cap <- pure (channel-capacity ch)
    e0 <- channel-is-empty ch
    f0 <- channel-is-full ch
    c0 <- channel-is-closed ch
    r0 <- channel-try-recv ch
    s1 <- channel-try-send ch (10 :: Nat)
    s2 <- channel-try-send ch (20 :: Nat)
    f1 <- channel-is-full ch
    l1 <- channel-len ch
    -- Full channel returns SendFull carrying the unsent message intact.
    s3 <- channel-try-send ch (30 :: Nat)
    -- Split endpoints share the same channel.
    case channel-split ch of
      (tx, rx) -> do
        _ <- sender-close tx
        c1 <- receiver-is-closed rx
        -- Sending on closed channel returns SendClosed carrying the unsent message.
        s4 <- sender-send tx 40
        -- Buffered items remain receivable in strict FIFO order.
        v1 <- receiver-recv rx
        v2 <- receiver-try-recv rx
        v3 <- receiver-recv rx
        e1 <- channel-is-empty ch
        pure (if cap == 2 && e0 && not f0 && not c0 && f1 && l1 == 2 && c1 && e1 then
          (case (r0, s1, s2, s3, s4, v1, v2, v3) of
            (Err RecvEmpty, Ok (), Ok (), Err (SendFull 30), Err (SendClosed 40), Ok 10, Ok 20, Err RecvClosed) -> 0
            _ -> 2)
          else 1)
"#,
        1,
    );
}

#[test]
fn channel_mpmc_backpressure_and_counted_values_zero_leaks() {
    expect_clean(
        "channel_mpmc",
        r#"
module Main where
  import Effect.Channel
  import Data.List
  import Data.Machine

  produce :: Sender (List Nat) -> I64 -> Nat ->{Channel, Diverge} Nat
  produce tx n x = if n == 0 then 0 else case sender-send tx [x, x + 1] of
    Ok () -> produce tx (wrapping-sub-i64 n 1) (x + 1)
    Err _ -> 999999

  consume :: Receiver (List Nat) -> I64 -> Nat ->{Channel, Diverge} Nat
  consume rx n acc = if n == 0 then acc else case receiver-recv rx of
    Ok xs -> consume rx (wrapping-sub-i64 n 1) (acc + sum-list 0 xs)
    Err _ -> acc

  work :: forall r. using (io :: Io r) => Sender (List Nat) -> Receiver (List Nat) ->{Async r, Cancel r, Channel, Diverge} Result LoadError (Nat, Nat, Nat, Nat)
  work tx rx = withScope $ \s -> do
    c1 <- spawn s (\() -> Ok (consume rx 500 0))
    c2 <- spawn s (\() -> Ok (consume rx 500 0))
    p1 <- spawn s (\() -> Ok (produce tx 500 1))
    p2 <- spawn s (\() -> Ok (produce tx 500 501))
    joinAllOrCancel s c1 c2 p1 p2

  main :: Unit ->{Async r, Cancel r, Channel, Diverge} Int
  main u = with (io = newIO ()) in do
    pair <- channel-pair 8
    case pair of
      (tx, rx) -> do
        res <- work tx rx
        pure (case res of
          -- Sum of (2*x + 1) for x in 1..1000 = 1000*1001 + 1000 = 1002000
          Ok (a, b, p1, p2) -> if p1 == 0 && p2 == 0 && a + b == 1002000 then 0 else 1
          Err _ -> 2)
"#,
        3,
    );
}

#[test]
fn channel_rendezvous_capacity_zero_and_close_wakes_blocked_senders_with_messages() {
    expect_clean(
        "channel_rendezvous",
        r#"
module Main where
  import Effect.Channel
  import Data.List

  rendezvous :: forall r. using (io :: Io r) => Channel (List Nat) ->{Async r, Cancel r, Channel, Diverge} Result LoadError (Nat, Nat)
  rendezvous ch = withScope $ \s -> do
    a <- spawn s (\() -> case channel-send ch [10, 20, 30] of
      Ok () -> Ok 1
      Err _ -> Ok 0)
    b <- spawn s (\() -> case channel-recv ch of
      Ok xs -> Ok (sum-list 0 xs)
      Err _ -> Ok 0)
    joinAllOrCancel s a b

  wake-on-close :: forall r. using (io :: Io r) => Channel (List Nat) ->{Async r, IO r, Cancel r, Channel, Diverge} Result LoadError (Nat, Nat)
  wake-on-close ch = withScope $ \s -> do
    -- Blocks because channel has capacity 0 and no receiver arrives;
    -- close wakes it and returns the unsent list intact!
    a <- spawn s (\() -> case channel-send ch [7, 8, 9] of
      Err (SendClosed returned) -> Ok (sum-list 0 returned)
      _ -> Ok 0)
    b <- spawn s (\() -> case ioSleep 15 of
      _ -> case channel-close ch of
        _ -> Ok 1)
    joinAllOrCancel s a b

  main :: Unit ->{Async r, IO r, Cancel r, Channel, Diverge} Int
  main u = with (io = newIO ()) in do
    ch0 <- channel-new (0 :: Nat)
    -- Non-blocking send on capacity-0 channel without a receiver returns SendFull with payload.
    try0 <- channel-try-send ch0 [1, 2]
    r1 <- rendezvous ch0
    ch1 <- channel-new (0 :: Nat)
    r2 <- wake-on-close ch1
    pure (case (try0, r1, r2) of
      (Err (SendFull xs), Ok (1, 60), Ok (24, 1)) -> if sum-list 0 xs == 3 then 0 else 3
      _ -> 1)
"#,
        2,
    );
}

#[test]
fn channel_raw_zero_string_nested_channels_and_drain() {
    expect_clean(
        "channel_reprs",
        r#"
module Main where
  import Effect.Channel
  import Data.List
  import Data.String

  main :: Unit ->{Channel, Diverge} Int
  main u = do
    -- Raw scalar zero must never be mistaken for empty/closed.
    zch <- channel-new 2
    zs <- channel-send zch (0 :: I64)
    zgot <- channel-try-recv zch
    -- Counted strings and drain.
    sch <- channel-new 4
    ss1 <- channel-send sch "alpha"
    ss2 <- channel-send sch "beta"
    drained <- channel-drain sch
    -- Nested channel carrying another channel handle.
    inner <- channel-new 1
    is1 <- channel-send inner (99 :: Nat)
    outer <- channel-new 1
    os1 <- channel-send outer inner
    got-inner <- channel-recv outer
    inner-val <- case got-inner of
      Ok ic -> channel-recv ic
      Err _ -> pure (Err RecvClosed)
    pure (case (zs, ss1, ss2, is1, os1, zgot, drained, inner-val) of
      (Ok (), Ok (), Ok (), Ok (), Ok (), Ok 0, Cons s1 (Cons s2 Nil), Ok 99) ->
        if s1 == "alpha" && s2 == "beta" then 0 else 2
      _ -> 1)
"#,
        1,
    );
}

// ---------------------------------------------------------------------------
// Linear ownership preservation and cancellation races (Concurrency Spec §4 & §11)
// ---------------------------------------------------------------------------

#[test]
fn channel_linear_message_preserved_across_full_closed_and_cancelled_sends() {
    expect_clean(
        "channel_linear_msg",
        r#"
module Main where
  import Effect.Channel

  -- Linear (%1) message passed through try-send, send-or-cancel, and select-send-recv:
  -- if not committed, the returned message MUST still be consumed exactly once.
  send-or-recover :: forall r. using (io :: Io r) => Channel Nat -> Nat %1 ->{Channel, Cancel r, Diverge} Nat
  send-or-recover ch msg = case channel-try-send ch msg of
    Ok () -> 0
    Err (SendFull back) ->
      (case channel-send-or-cancel ch back of
        Ok () -> 0
        Err (SendClosed back2) -> back2
        Err (SendFull back2) -> back2
        Err (SendCancelled back2) -> back2)
    Err (SendClosed back) -> back
    Err (SendCancelled back) -> back

  main :: Unit ->{Channel, Cancel r, Diverge} Int
  main u = with (io = newIO ()) in do
    ch <- channel-new 1
    s1 <- channel-send ch (10 :: Nat)
    _ <- channel-close ch
    -- Channel is closed: linear message 77 is returned back intact!
    back <- send-or-recover ch 77
    first <- channel-recv ch
    pure (case (s1, first) of
      (Ok (), Ok 10) -> if back == 77 then 0 else 1
      _ -> 2)
"#,
        1,
    );
}

#[test]
fn channel_cancellation_racing_send_never_loses_or_duplicates_message() {
    expect_clean(
        "channel_cancel_race",
        r#"
module Main where
  import Effect.Channel
  import Data.List
  import Data.Machine

  -- Every iteration races a sender (`channel-send-or-cancel`), a receiver
  -- (`channel-recv-or-cancel`), and an immediate sibling failure (`Err`).
  -- Accounting invariant: the message `[10, 20, 12]` (sum 42) must appear
  -- in EXACTLY ONE place:
  --   * received by the receiver, OR
  --   * returned to the sender in `Err (SendCancelled returned)`, OR
  --   * still buffered inside the channel (never lost, never duplicated!).
  round-work :: forall r. using (io :: Io r) =>
                Channel (List Nat) -> Channel Nat -> Channel Nat
                ->{Async r, Cancel r, Channel, Diverge} Result LoadError (Nat, Nat, Nat)
  round-work ch sent-report recv-report = withScope $ \s -> do
    a <- spawn s (\() ->
      let tag = case channel-send-or-cancel ch [10, 20, 12] of
                  Ok () -> 1
                  Err (SendCancelled back) -> sum-list 0 back
                  Err (SendClosed back) -> sum-list 0 back
                  Err (SendFull back) -> sum-list 0 back in
      case channel-send sent-report tag of
        _ -> Ok 0)
    b <- spawn s (\() ->
      let tag = case channel-recv-or-cancel ch of
                  Ok xs -> sum-list 0 xs
                  Err _ -> 0 in
      case channel-send recv-report tag of
        _ -> Ok 0)
    c <- spawn s (\() -> Err (LoadError 1))
    joinAllOrCancel s a b c

  check-round :: forall r. using (io :: Io r) => Nat ->{Async r, Cancel r, Channel, Diverge} Bool
  check-round cap = do
    ch <- channel-new cap
    sent-report <- channel-new 1
    recv-report <- channel-new 1
    outcome <- round-work ch sent-report recv-report
    s-res <- channel-recv sent-report
    r-res <- channel-recv recv-report
    left <- channel-try-recv ch
    let left-sum = case left of
                     Ok xs -> sum-list 0 xs
                     Err _ -> 0
    pure (case (outcome, s-res, r-res) of
      (Err _, Ok s-val, Ok r-val) ->
        -- Case 1: send committed (s-val == 1): either receiver got 42 (and buffer empty) OR buffer has 42 (and receiver got 0).
        if s-val == 1 then (r-val == 42 && left-sum == 0) || (r-val == 0 && left-sum == 42)
        -- Case 2: send returned cancelled (s-val == 42): neither receiver nor buffer may have it.
        else s-val == 42 && r-val == 0 && left-sum == 0
      _ -> False)

  repeat-rounds :: forall r. using (io :: Io r) => Nat -> I64 ->{Async r, Cancel r, Channel, Diverge} Bool
  repeat-rounds cap n = if n == 0 then True else do
    ok <- check-round cap
    if ok then repeat-rounds cap (wrapping-sub-i64 n 1) else pure False

  main :: Unit ->{Async r, Cancel r, Channel, Diverge} Int
  main u = with (io = newIO ()) in do
    ok0 <- repeat-rounds 0 150
    ok1 <- repeat-rounds 1 150
    pure (if ok0 && ok1 then 0 else 1)
"#,
        2,
    );
}

// ---------------------------------------------------------------------------
// Multi-channel atomic `select` combinators
// ---------------------------------------------------------------------------

#[test]
fn select_heterogeneous_recv2_recv3_send_recv_send2_and_recv_any() {
    expect_clean(
        "select_all_forms",
        r#"
module Main where
  import Effect.Channel
  import Data.List
  import Data.String

  -- 1. Heterogeneous select-recv2 across Channel Nat and Channel String.
  test-recv2 :: forall r. using (io :: Io r) => Unit ->{Async r, IO r, Cancel r, Channel, Diverge} Bool
  test-recv2 u = do
    ch-num <- (channel-new (1 :: Nat) :: Channel Nat)
    ch-str <- channel-new (1 :: Nat)
    res <- withScope $ \s -> do
      a <- spawn s (\() -> case ioSleep 15 of
        _ -> case channel-send ch-str "hello" of
          _ -> Ok 0)
      b <- spawn s (\() -> case select-recv2 ch-num ch-str of
        SelectSecond (Ok s) -> Ok (if s == "hello" then 1 else 0)
        _ -> Ok 0)
      joinAllOrCancel s a b
    pure (case res of
      Ok (0, 1) -> True
      _ -> False)

  -- 2. select-recv3 picks third ready channel.
  test-recv3 :: Unit ->{Channel, Diverge} Bool
  test-recv3 u = do
    c1 <- (channel-new (1 :: Nat) :: Channel Nat)
    c2 <- (channel-new (1 :: Nat) :: Channel Nat)
    c3 <- channel-new (1 :: Nat)
    s3 <- channel-send c3 (777 :: Nat)
    out <- select-recv3 c1 c2 c3
    pure (case (s3, out) of
      (Ok (), Select3Third (Ok 777)) -> True
      _ -> False)

  -- 3. select-send-recv preserves linear send message when recv wins,
  --    and transfers it when send wins.
  test-send-recv :: Unit ->{Channel, Diverge} Bool
  test-send-recv u = do
    tx <- channel-new (1 :: Nat)
    rx <- channel-new (1 :: Nat)
    -- Fill tx so send cannot proceed; put value in rx so recv wins and returns unsent msg!
    st1 <- channel-send tx [1, 2]
    sr1 <- channel-send rx (55 :: Nat)
    o1 <- select-send-recv tx [9, 10] rx
    -- Empty tx and leave rx empty: send wins (`SentOk`).
    dr1 <- channel-recv tx
    o2 <- select-send-recv tx [3, 4] rx
    got <- channel-recv tx
    pure (case (st1, sr1, dr1, o1, o2, got) of
      (Ok (), Ok (), Ok _, Received returned (Ok 55), SentOk, Ok sent) ->
        sum-list 0 returned == 19 && sum-list 0 sent == 7
      _ -> False)

  -- 4. select-send2 preserves the losing send message and commits the winning one.
  test-send2 :: Unit ->{Channel, Diverge} Bool
  test-send2 u = do
    tx1 <- channel-new (1 :: Nat)
    tx2 <- channel-new (1 :: Nat)
    -- Fill tx1 so tx2 must win; msg1 ([10, 20]) is returned intact in Send2SecondOk!
    st1 <- channel-send tx1 [1]
    o1 <- select-send2 tx1 [10, 20] tx2 [30, 40]
    got2 <- channel-recv tx2
    pure (case (st1, o1, got2) of
      (Ok (), Send2SecondOk returned1, Ok sent2) ->
        sum-list 0 returned1 == 30 && sum-list 0 sent2 == 70
      _ -> False)

  -- 5. select-recv-any over a dynamic List (Channel Nat).
  test-recv-any :: Unit ->{Channel, Diverge} Bool
  test-recv-any u = do
    c0 <- (channel-new (1 :: Nat) :: Channel Nat)
    c1 <- (channel-new (1 :: Nat) :: Channel Nat)
    c2 <- (channel-new (1 :: Nat) :: Channel Nat)
    c3 <- (channel-new (1 :: Nat) :: Channel Nat)
    s2 <- channel-send c2 (888 :: Nat)
    let chs = Cons c0 (Cons c1 (Cons c2 (Cons c3 Nil)))
    got <- select-recv-any chs
    empty-none <- try-select-recv-any chs
    pure (case (s2, got, empty-none) of
      (Ok (), Some (2, Ok 888), None) -> True
      _ -> False)

  main :: Unit ->{Async r, IO r, Cancel r, Channel, Diverge} Int
  main u = with (io = newIO ()) in do
    b1 <- test-recv2 ()
    b2 <- test-recv3 ()
    b3 <- test-send-recv ()
    b4 <- test-send2 ()
    b5 <- test-recv-any ()
    pure (if b1 && b2 && b3 && b4 && b5 then 0 else 1)
"#,
        2,
    );
}

#[test]
fn select_timeout_cancellation_and_self_select_clean_up_losing_registrations() {
    expect_clean(
        "select_timeout_cancel_self",
        r#"
module Main where
  import Effect.Channel
  import Data.List

  -- Self-select (send and recv on the SAME capacity-0 channel) must not deadlock,
  -- must time out cleanly, return the unsent message, and leave zero stale waiters.
  test-self-select :: forall r. using (io :: Io r) => Unit ->{Channel, Cancel r, Diverge} Bool
  test-self-select u = do
    ch <- channel-new (0 :: Nat)
    o <- select-send-recv-timeout 15 ch [5, 6, 7] ch
    pure (case o of
      SendRecvTimedOut back -> sum-list 0 back == 18
      _ -> False)

  -- Cancelled select-recv2-or-cancel unregisters from BOTH channels cleanly so
  -- subsequent sends/recvs on those channels are never stolen by stale waiters.
  test-cancel-cleanup :: forall r. using (io :: Io r) => Unit ->{Async r, IO r, Cancel r, Channel, Diverge} Bool
  test-cancel-cleanup u = do
    c1 <- channel-new (1 :: Nat)
    c2 <- channel-new (1 :: Nat)
    res <- withScope $ \s -> do
      a <- spawn s (\() -> Ok (select-recv2-or-cancel c1 c2))
      b <- spawn s (\() -> case ioSleep 15 of
        _ -> Err (LoadError 1))
      joinAllOrCancel s a b
    -- After cancellation, both channels must deliver fresh items directly.
    s1 <- channel-send c1 (101 :: Nat)
    s2 <- channel-send c2 (202 :: Nat)
    v1 <- channel-try-recv c1
    v2 <- channel-try-recv c2
    pure (case (res, s1, s2, v1, v2) of
      (Err _, Ok (), Ok (), Ok 101, Ok 202) -> True
      _ -> False)

  -- Timeout on select-recv-any-timeout returns SelectTimedOut cleanly.
  test-any-timeout :: forall r. using (io :: Io r) => Unit ->{Channel, Cancel r, Diverge} Bool
  test-any-timeout u = do
    c1 <- (channel-new (1 :: Nat) :: Channel Nat)
    c2 <- (channel-new (1 :: Nat) :: Channel Nat)
    w <- select-recv-any-timeout 15 [c1, c2]
    pure (case w of
      SelectTimedOut -> True
      _ -> False)

  main :: Unit ->{Async r, IO r, Cancel r, Channel, Diverge} Int
  main u = with (io = newIO ()) in do
    b1 <- test-self-select ()
    b2 <- test-cancel-cleanup ()
    b3 <- test-any-timeout ()
    pure (if b1 && b2 && b3 then 0 else 1)
"#,
        2,
    );
}

// ---------------------------------------------------------------------------
// Structured task `race` combinators
// ---------------------------------------------------------------------------

#[test]
fn race_cancels_loser_and_awaits_cleanup_acknowledgment() {
    expect_clean(
        "race_cleanup",
        r#"
module Main where
  import Effect.Channel

  -- Losing branch loops until cancellation arrives, then sends `99` on
  -- `cleanup-ch` before returning. `race` MUST NOT return until `99` has
  -- already been sent (cleanup acknowledged)!
  slow-with-cleanup :: forall r. using (io :: Io r) => Channel Nat ->{IO r, Cancel r, Channel, Diverge} Nat
  slow-with-cleanup cleanup-ch = case pollCancel () of
    True -> case channel-send cleanup-ch 99 of
      _ -> 0
    False -> case ioSleep 5 of
      _ -> slow-with-cleanup cleanup-ch

  main :: Unit ->{Async r, IO r, Cancel r, Channel, Diverge} Int
  main u = with (io = newIO ()) in do
    cleanup-ch <- channel-new (1 :: Nat)
    winner <- race (\() -> (42 :: Nat)) (\() -> slow-with-cleanup cleanup-ch)
    -- Non-blocking check immediately after `race` returns: cleanup MUST already be done!
    cleaned <- channel-try-recv cleanup-ch
    pure (case (winner, cleaned) of
      (SelectFirst 42, Ok 99) -> 0
      _ -> 1)
"#,
        3,
    );
}

#[test]
fn race3_race_ok_race_first_race_timeout_and_concurrently() {
    expect_clean(
        "race_combinators",
        r#"
module Main where
  import Effect.Channel

  -- 1. race-ok: fast Err on left does NOT cancel slow Ok on right!
  test-race-ok-fallback :: forall r. using (io :: Io r) => Unit ->{Async r, IO r, Cancel r, Diverge} Bool
  test-race-ok-fallback u =
    let res = race-ok
                (\() -> (Err (1 :: Nat) :: Result Nat Nat))
                (\() -> case ioSleep 15 of _ -> Ok (77 :: Nat)) in
    case res of
      Ok (SelectSecond 77) -> True
      _ -> False

  -- 2. race-ok: when both fail, returns Err (e1, e2).
  test-race-ok-both-err :: forall r. using (io :: Io r) => Unit ->{Async r, Cancel r, Diverge} Bool
  test-race-ok-both-err u =
    let res = race-ok
                (\() -> (Err (10 :: Nat) :: Result Nat Nat))
                (\() -> (Err (20 :: Nat) :: Result Nat Nat)) in
    case res of
      Err (10, 20) -> True
      _ -> False

  -- 3. race-ok: fast Ok cancels slow sibling and awaits cleanup.
  spin-ok :: forall r. using (io :: Io r) => Channel Nat ->{IO r, Cancel r, Channel, Diverge} Result Nat Nat
  spin-ok ch = case pollCancel () of
    True -> case channel-send ch 55 of _ -> Err 0
    False -> case ioSleep 5 of _ -> spin-ok ch

  test-race-ok-cancels-loser :: forall r. using (io :: Io r) => Unit ->{Async r, IO r, Cancel r, Channel, Diverge} Bool
  test-race-ok-cancels-loser u = do
    ch <- channel-new (1 :: Nat)
    res <- pure (race-ok (\() -> (Ok (88 :: Nat) :: Result Nat Nat)) (\() -> spin-ok ch))
    cleaned <- channel-try-recv ch
    pure (case (res, cleaned) of
      (Ok (SelectFirst 88), Ok 55) -> True
      _ -> False)

  -- 4. race3: middle branch wins immediately while others wait on cancel.
  spin-nat :: forall r. using (io :: Io r) => Unit ->{IO r, Cancel r, Diverge} Nat
  spin-nat u = case pollCancel () of
    True -> 0
    False -> case ioSleep 5 of _ -> spin-nat ()

  test-race3 :: forall r. using (io :: Io r) => Unit ->{Async r, IO r, Cancel r, Diverge} Bool
  test-race3 u =
    case race3 (\() -> spin-nat ()) (\() -> (333 :: Nat)) (\() -> spin-nat ()) of
      Select3Second 333 -> True
      _ -> False

  -- 5. race-timeout: returns Some when work finishes in time, None when deadline wins
  --    (and awaits cleanup!).
  test-race-timeout :: forall r. using (io :: Io r) => Unit ->{Async r, IO r, Cancel r, Channel, Diverge} Bool
  test-race-timeout u = do
    fast <- pure (race-timeout 500 (\() -> (123 :: Nat)))
    ch <- channel-new (1 :: Nat)
    slow <- pure (race-timeout 15 (\() -> case spin-ok ch of _ -> (0 :: Nat)))
    cleaned <- channel-try-recv ch
    pure (case (fast, slow, cleaned) of
      (Some 123, None, Ok 55) -> True
      _ -> False)

  -- 6. concurrently-or-cancel runs two fallible tasks and pairs their results.
  test-concurrently :: forall r. using (io :: Io r) => Unit ->{Async r, Cancel r, Diverge} Bool
  test-concurrently u =
    case concurrently-or-cancel (\() -> (Ok (11 :: Nat) :: Result Nat Nat)) (\() -> (Ok (22 :: Nat) :: Result Nat Nat)) of
      Ok (11, 22) -> True
      _ -> False

  main :: Unit ->{Async r, IO r, Cancel r, Channel, Diverge} Int
  main u = with (io = newIO ()) in do
    b1 <- pure (test-race-ok-fallback ())
    b2 <- pure (test-race-ok-both-err ())
    b3 <- test-race-ok-cancels-loser ()
    b4 <- pure (test-race3 ())
    b5 <- test-race-timeout ()
    b6 <- pure (test-concurrently ())
    pure (if b1 && b2 && b3 && b4 && b5 && b6 then 0 else 1)
"#,
        2,
    );
}

// ---------------------------------------------------------------------------
// Wide scalar payloads (Seed compiler supports U128/I128 boxed-wide bridge)
// ---------------------------------------------------------------------------

#[test]
fn channel_wide_u128_payloads_round_trip() {
    if std::env::var("CINCH_TEST_COMPILER").is_ok() {
        // Self-hosted RuntimeIr currently defers I128/U128 uniform cell boxing
        // (matching MVar/RwLock); test on the Rust seed directly.
        return;
    }
    expect_clean(
        "channel_wide",
        r#"
module Main where
  import Effect.Channel
  import Data.Wide

  main :: Unit ->{Channel, Diverge} Int
  main u = do
    ch <- channel-new 2
    s1 <- channel-send ch (18446744073709551617 :: U128)
    s2 <- channel-send ch max-bound-u128
    a <- channel-recv ch
    b <- channel-try-recv ch
    _ <- channel-close ch
    c <- channel-send ch (0 :: U128)
    pure (case (s1, s2, a, b, c) of
      (Ok (), Ok (), Ok v1, Ok v2, Err (SendClosed v3)) ->
        if eq-u128 v1 18446744073709551617 && eq-u128 v2 max-bound-u128 && eq-u128 v3 0 then 0 else 1
      _ -> 2)
"#,
        1,
    );
}

// ---------------------------------------------------------------------------
// Temporal liveness contract (`fair_handoff`)
// ---------------------------------------------------------------------------

#[test]
fn channel_discharges_fair_handoff_liveness_contract() {
    expect_clean(
        "channel_fair_handoff",
        r#"
module Main where
  import Effect.Channel

  relay :: Channel Nat -> Nat ->{Channel, Diverge} Result RecvError Nat
  relay ch x = case channel-send ch x of
    Ok () -> channel-recv ch
    Err _ -> Err RecvClosed

  contract liveness channelFair for relay where
    eventually = (fair_handoff)

  main :: Int
  main = 0
"#,
        1,
    );
}

// ---------------------------------------------------------------------------
// Required static refusals (Concurrency Spec §3, §4, §11)
// ---------------------------------------------------------------------------

#[test]
fn channel_of_unshareable_bytes_cannot_cross_into_two_tasks() {
    expect_refused(
        "channel_unshareable",
        r#"
module Main where
  import Effect.Channel

  peek-len :: Channel Bytes ->{Channel, Diverge} Nat
  peek-len ch = case channel-recv ch of
    Ok b -> bytes-len b
    Err _ -> 0

  work :: forall r. using (io :: Io r) => Channel Bytes ->{Async r, Cancel r, Channel, Diverge} Result LoadError (Nat, Nat)
  work ch = withScope $ \s -> do
    a <- spawn s (\() -> Ok (peek-len ch))
    b <- spawn s (\() -> Ok (peek-len ch))
    joinAllOrCancel s a b

  main :: Int
  main = 0
"#,
        "shareable evidence",
    );
}

#[test]
fn channel_access_cannot_be_hidden_in_pure_function() {
    expect_refused(
        "channel_pure",
        r#"
module Main where
  import Effect.Channel

  bad :: Channel Nat -> Bool
  bad ch = channel-is-closed ch

  main :: Int
  main = 0
"#,
        "effect rows do not match",
    );
}

#[test]
fn channel_intrinsic_cannot_be_redeclared_as_pure() {
    expect_refused(
        "channel_pure_intrinsic",
        r#"
module Main where
  foreign import ccall "cinch.runtime.channelNew" bad :: forall a. I64 -> ChannelCell a

  main :: Int
  main = 0
"#,
        "ChannelCell",
    );
}

#[test]
fn channel_and_select_kernel_carriers_cannot_be_redefined() {
    expect_refused(
        "redefine_channel_cell",
        r#"
module Main where
  data ChannelCell a where
    Forged :: a -> ChannelCell a

  main :: Int
  main = 0
"#,
        "ChannelCell",
    );
    expect_refused(
        "redefine_select_cell",
        r#"
module Main where
  data SelectCell where
    ForgedSel :: SelectCell

  main :: Int
  main = 0
"#,
        "SelectCell",
    );
}

#[test]
fn losing_linear_message_on_cancelled_send_is_rejected_at_compile_time() {
    // Concurrency spec §4 & §11:
    // 1. Dropping a linear (%1) message on a cancelled branch is statically refused.
    expect_refused(
        "linear_msg_dropped_branch",
        r#"
module Main where
  import Effect.Channel

  bad-send :: forall r. using (io :: Io r) => Channel Nat -> Nat %1 ->{Channel, Cancel r, Diverge} Bool
  bad-send ch msg = case pollCancel () of
    True -> False
    False -> case channel-send-or-cancel ch msg of
      Ok () -> True
      Err _ -> False

  main :: Int
  main = 0
"#,
        "multiplicity %1",
    );
    // 2. Sending the same linear (%1) message twice is statically refused.
    expect_refused(
        "linear_msg_duplicated",
        r#"
module Main where
  import Effect.Channel

  bad-dup :: Channel Nat -> Channel Nat -> Nat %1 ->{Channel, Diverge} Send2Outcome Nat Nat
  bad-dup ch1 ch2 msg = select-send2 ch1 msg ch2 msg

  main :: Int
  main = 0
"#,
        "multiplicity %1",
    );
    // 3. Discarding the Result (SendError a) Unit of a send without checking it
    //    (JPL rule 7) is statically refused.
    expect_refused(
        "send_result_discarded",
        r#"
module Main where
  import Effect.Channel

  bad-discard :: forall r. using (io :: Io r) => Channel Nat -> Nat %1 ->{Channel, Cancel r, Diverge} Unit
  bad-discard ch msg = do
    _ <- channel-send-or-cancel ch msg
    pure ()

  main :: Int
  main = 0
"#,
        "Result",
    );
}
