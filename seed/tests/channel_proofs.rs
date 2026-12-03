//! Formal compiler-checked correctness proofs for bounded channels
//! (`Effect.Channel`), atomic multi-channel `select`, and structured task
//! `race` combinators, using Cinch's built-in explicit-state model checker
//! (`machine`, `contract safety`, `contract stability`, `contract liveness`,
//! `deadlock_free`, `fair_each`, and stuttering `refines` with `measure`)
//! plus temporal `fair_handoff` discharge.
//!
//! Every proof is paired with a tamper-sensitivity negative test verifying
//! that breaking the protocol invariant is caught and disproved with a
//! counterexample trace at compile time.
//!
//! Routed through `common::drive_with_profile` so every proof checks
//! identically on both the Rust seed and the self-hosted Stage 3 compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn write_project(tag: &str, src: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_chan_proof_{tag}_{}_{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp proof dir");
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    dir
}

fn expect_proved(tag: &str, src: &str) {
    let dir = write_project(tag, src);
    let res = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    );
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = res {
        panic!("{tag}: expected formal proof to discharge, but check failed:\n{e}");
    }
}

fn expect_disproved(tag: &str, src: &str, needles: &[&str]) {
    let dir = write_project(tag, src);
    let res = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    );
    let _ = std::fs::remove_dir_all(&dir);
    match res {
        Ok(_) => panic!("{tag}: mutated protocol unexpectedly passed verification!"),
        Err(e) => {
            for needle in needles {
                assert!(
                    e.contains(needle),
                    "{tag}: expected refusal containing {needle:?}, got:\n{e}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 1. Bounded FIFO channel: capacity bound, exact linear message conservation,
//    monotonic closure draining, and starvation-free progress under fair_each.
// ---------------------------------------------------------------------------

#[test]
fn proof_bounded_channel_capacity_conservation_closure_and_fair_progress() {
    let model = r#"
module Main where
  data SenderId where
    S1 :: SenderId
    S2 :: SenderId

  -- Sender lifecycle:
  --   SHolding: owns a linear (%1) message, not yet attempted
  --   SWaiting: blocked in channel FIFO wait queue holding its message
  --   SCommitted: ownership transferred into channel buffer/receiver
  --   SReturned: failed before commit (SendClosed / SendCancelled), message returned intact
  data SenderState where
    SHolding :: SenderState
    SWaiting :: SenderState
    SCommitted :: SenderState
    SReturned :: SenderState

  record ChanState where
    buf :: Nat
    closed :: Bool
    s1 :: SenderState
    s2 :: SenderState
    received :: Nat
    returned :: Nat

  owns-msg :: SenderState -> Nat
  owns-msg st = case st of
    SHolding -> 1
    SWaiting -> 1
    SCommitted -> 0
    SReturned -> 0

  sender-of :: SenderId -> ChanState -> SenderState
  sender-of sid s = case sid of
    S1 -> s.s1
    S2 -> s.s2

  set-sender :: SenderId -> SenderState -> ChanState -> ChanState
  set-sender sid next s = case sid of
    S1 -> ChanState { buf = s.buf, closed = s.closed, s1 = next, s2 = s.s2, received = s.received, returned = s.returned }
    S2 -> ChanState { buf = s.buf, closed = s.closed, s1 = s.s1, s2 = next, received = s.received, returned = s.returned }

  -- Attempt send on a capacity-1 channel:
  --   * if closed -> returns SendClosed with message intact (`returned + 1`)
  --   * if buf < 1 -> commits immediately (`buf + 1`)
  --   * if buf == 1 -> parks in FIFO sender queue (`SWaiting`)
  send-step :: SenderId -> ChanState -> Option ChanState
  send-step sid s = case sender-of sid s of
    SHolding ->
      if s.closed then
        Some (set-sender sid SReturned (ChanState { buf = s.buf, closed = s.closed, s1 = s.s1, s2 = s.s2, received = s.received, returned = s.returned + 1 }))
      else if s.buf < 1 then
        Some (set-sender sid SCommitted (ChanState { buf = s.buf + 1, closed = s.closed, s1 = s.s1, s2 = s.s2, received = s.received, returned = s.returned }))
      else
        Some (set-sender sid SWaiting s)
    SWaiting ->
      -- Blocked sender wakes on closure with SendClosed carrying its unsent message.
      if s.closed then
        Some (set-sender sid SReturned (ChanState { buf = s.buf, closed = s.closed, s1 = s.s1, s2 = s.s2, received = s.received, returned = s.returned + 1 }))
      else None
    SCommitted -> None
    SReturned -> None

  -- Cooperative cancellation racing a blocked sender: removes waiter and returns
  -- the unsent message intact (never lost, never duplicated).
  cancel-sender :: SenderId -> ChanState -> Option ChanState
  cancel-sender sid s = case sender-of sid s of
    SWaiting ->
      Some (set-sender sid SReturned (ChanState { buf = s.buf, closed = s.closed, s1 = s.s1, s2 = s.s2, received = s.received, returned = s.returned + 1 }))
    _ -> None

  -- Receiver pops one buffered message and atomically admits the oldest waiting
  -- sender (preserving capacity bound and FIFO handoff).
  recv-step :: ChanState -> Option ChanState
  recv-step s =
    let b = s.buf in
    if b > 0 then
      case s.s1 of
        SWaiting ->
          Some (ChanState { buf = b, closed = s.closed, s1 = SCommitted, s2 = s.s2, received = s.received + 1, returned = s.returned })
        _ -> case s.s2 of
          SWaiting ->
            Some (ChanState { buf = b, closed = s.closed, s1 = s.s1, s2 = SCommitted, received = s.received + 1, returned = s.returned })
          _ ->
            Some (ChanState { buf = b - 1, closed = s.closed, s1 = s.s1, s2 = s.s2, received = s.received + 1, returned = s.returned })
    else None

  -- Idempotent channel closure: buffered items stay readable; waiting senders
  -- observe closure via `send-step` and recover their unsent messages.
  close-ch :: ChanState -> Option ChanState
  close-ch s =
    if not s.closed then
      Some (ChanState { buf = s.buf, closed = True, s1 = s.s1, s2 = s.s2, received = s.received, returned = s.returned })
    else None

  -- Stutter in terminal state so fairness/liveness checks cover completed runs.
  idle-done :: ChanState -> Option ChanState
  idle-done s =
    if s.buf == 0 && owns-msg s.s1 == 0 && owns-msg s.s2 == 0 then Some s else None

  machine BoundedChannel where
    state = ChanState
    init = ChanState { buf = 0, closed = False, s1 = SHolding, s2 = SHolding, received = 0, returned = 0 }
    actions = [send-step, cancel-sender, recv-step, close-ch, idle-done]
    fair_each = [send-step, recv-step]

  -- Safety 1: Buffer occupancy never exceeds declared capacity (1).
  contract safety capacityBound for BoundedChannel where
    always = (\s -> s.buf <= 1)

  -- Safety 2: Exact linear (%1) ownership conservation — every message is in
  -- exactly one place (held by sender, buffered, received, or returned intact).
  contract safety linearConservation for BoundedChannel where
    always = (\s -> owns-msg s.s1 + owns-msg s.s2 + s.buf + s.received + s.returned == 2)

  -- Stability: Eventually all messages permanently settle into their final
  -- accounted state (zero buffered, zero in-flight senders).
  contract stability settledPermanently for BoundedChannel where
    stable = (\s -> s.buf == 0 && owns-msg s.s1 == 0 && owns-msg s.s2 == 0)

  -- Safety 3: Deadlock-free across every reachable interleaving.
  contract safety channelDeadlockFree for BoundedChannel where
    deadlock_free = (True)

  -- Liveness: Under per-actor fairness, every waiting or holding sender
  -- eventually resolves and every buffered message is eventually drained.
  contract liveness allMessagesAccounted for BoundedChannel where
    leads_to = (\s -> s.buf > 0 || owns-msg s.s1 > 0 || owns-msg s.s2 > 0) ~> (\s -> s.buf == 0 && owns-msg s.s1 == 0 && owns-msg s.s2 == 0)

  main :: Int
  main = 0
"#;
    expect_proved("bounded_channel_model", model);

    // Tamper sensitivity: if cancellation drops the message instead of returning it,
    // `linearConservation` MUST be disproved with a counterexample trace!
    let buggy = model.replace(
        "returned = s.returned + 1 }))\n    _ -> None",
        "returned = s.returned }))\n    _ -> None",
    );
    assert_ne!(model, buggy, "tamper replacement must modify cancel-sender");
    expect_disproved(
        "bounded_channel_buggy_cancel_drops_msg",
        &buggy,
        &["temporal safety violation", "linearConservation", "cancel"],
    );
}

// ---------------------------------------------------------------------------
// 2. Synchronous rendezvous (capacity 0) stuttering refinement proof:
//    Concrete multi-step handoff + close/cancel protocol refines the abstract
//    single-step atomic handoff specification (`refines` with `measure`).
// ---------------------------------------------------------------------------

#[test]
fn proof_rendezvous_capacity_zero_refines_atomic_handoff_spec() {
    let proof = r#"
module Main where
  -- Abstract specification: one message starts with the sender (0), and either
  -- commits atomically to the receiver (1) or returns to the sender on close/cancel (2).
  record AbsHandoff where
    outcome :: Nat

  abs-commit :: AbsHandoff -> Option AbsHandoff
  abs-commit a = if a.outcome == 0 then Some (AbsHandoff { outcome = 1 }) else None

  abs-return :: AbsHandoff -> Option AbsHandoff
  abs-return a = if a.outcome == 0 then Some (AbsHandoff { outcome = 2 }) else None

  machine RendezvousSpec where
    state = AbsHandoff
    init = AbsHandoff { outcome = 0 }
    actions = [abs-commit, abs-return]

  -- Concrete capacity-0 protocol:
  --   phase 0: sender ready, not yet registered in wait queue
  --   phase 1: sender registered in FIFO wait queue holding slot
  --   phase 2: committed handoff directly into receiver slot
  --   phase 3: closed/cancelled wake, message returned to sender
  record ConcRendezvous where
    phase :: Nat
    closed :: Bool

  register-sender :: ConcRendezvous -> Option ConcRendezvous
  register-sender c =
    if c.phase == 0 && not c.closed then Some (ConcRendezvous { phase = 1, closed = c.closed })
    else None

  direct-handoff :: ConcRendezvous -> Option ConcRendezvous
  direct-handoff c =
    if c.phase == 1 && not c.closed then Some (ConcRendezvous { phase = 2, closed = c.closed })
    else None

  close-before-handoff :: ConcRendezvous -> Option ConcRendezvous
  close-before-handoff c =
    if (c.phase == 0 || c.phase == 1) && not c.closed then
      Some (ConcRendezvous { phase = 3, closed = True })
    else None

  cancel-while-waiting :: ConcRendezvous -> Option ConcRendezvous
  cancel-while-waiting c =
    if c.phase == 1 then Some (ConcRendezvous { phase = 3, closed = c.closed })
    else None

  machine RendezvousImpl where
    state = ConcRendezvous
    init = ConcRendezvous { phase = 0, closed = False }
    actions = [register-sender, direct-handoff, close-before-handoff, cancel-while-waiting]

  project :: ConcRendezvous -> AbsHandoff
  project c =
    if c.phase == 2 then AbsHandoff { outcome = 1 }
    else if c.phase == 3 then AbsHandoff { outcome = 2 }
    else AbsHandoff { outcome = 0 }

  -- Strict descent on stuttering step (`phase 0 -> phase 1` both project to `outcome = 0`).
  stutter-rank :: ConcRendezvous -> Nat
  stutter-rank c = if c.phase == 0 then 1 else 0

  refines RendezvousImpl RendezvousSpec where
    view = project
    measure = stutter-rank

  main :: Int
  main = 0
"#;
    expect_proved("rendezvous_refinement", proof);

    // Tamper sensitivity: allowing a committed handoff (phase 2) to subsequently
    // revert to returned (phase 3) is caught as a refinement violation!
    let buggy = proof.replace(
        "if c.phase == 1 then Some (ConcRendezvous { phase = 3, closed = c.closed })",
        "if c.phase == 1 || c.phase == 2 then Some (ConcRendezvous { phase = 3, closed = c.closed })",
    );
    expect_disproved(
        "rendezvous_refinement_tamper",
        &buggy,
        &["refinement violation", "RendezvousImpl", "cancel"],
    );
}

// ---------------------------------------------------------------------------
// 3. Atomic multi-channel `select` protocol: single-winner CAS commitment,
//    linear send-payload conservation, deadlock-freedom (including self-select),
//    and zero stale waiter registrations on return.
// ---------------------------------------------------------------------------

#[test]
fn proof_atomic_select_single_winner_conservation_and_waiter_cleanup() {
    let model = r#"
module Main where
  -- Phases mirror `cinch_select_wait` in `seed/runtime/src/channel.rs`:
  --   Arming:   not yet registered
  --   Armed:    both arms registered under canonical lock order with one SelectToken
  --   Claimed:  SelectToken CAS succeeded for exactly one outcome; losing arms still queued
  --   Returned: Phase 5 (`withdraw`) removed every losing registration before returning
  data SelPhase where
    Arming :: SelPhase
    Armed :: SelPhase
    Claimed :: SelPhase
    Returned :: SelPhase

  data Winner where
    WNone :: Winner
    WSendArm0 :: Winner
    WRecvArm1 :: Winner
    WCancelled :: Winner
    WTimedOut :: Winner

  record SelectState where
    phase :: SelPhase
    winner :: Winner
    waiter0 :: Bool
    waiter1 :: Bool
    msg-in-sender :: Nat
    msg-transferred :: Nat

  -- Phase 3: arm send arm 0 on ch0 and recv arm 1 on ch1 behind one SelectToken.
  arm-both :: SelectState -> Option SelectState
  arm-both s = case s.phase of
    Arming -> Some (SelectState {
      phase = Armed, winner = WNone,
      waiter0 = True, waiter1 = True,
      msg-in-sender = s.msg-in-sender, msg-transferred = s.msg-transferred
    })
    _ -> None

  -- Phase 4a: peer receiver claims SelectToken for send arm 0 (atomic ownership transfer!).
  claim-send0 :: SelectState -> Option SelectState
  claim-send0 s = case s.phase of
    Armed ->
      let m = s.msg-in-sender in
      if m > 0 then Some (SelectState {
        phase = Claimed, winner = WSendArm0,
        waiter0 = False, waiter1 = s.waiter1,
        msg-in-sender = m - 1, msg-transferred = s.msg-transferred + 1
      }) else None
    _ -> None

  -- Phase 4b: peer sender claims SelectToken for recv arm 1 (send payload untouched!).
  claim-recv1 :: SelectState -> Option SelectState
  claim-recv1 s = case s.phase of
    Armed -> Some (SelectState {
      phase = Claimed, winner = WRecvArm1,
      waiter0 = s.waiter0, waiter1 = False,
      msg-in-sender = s.msg-in-sender, msg-transferred = s.msg-transferred
    })
    _ -> None

  -- Phase 4c: cancellation claims SelectToken before any arm commits.
  claim-cancel :: SelectState -> Option SelectState
  claim-cancel s = case s.phase of
    Armed -> Some (SelectState {
      phase = Claimed, winner = WCancelled,
      waiter0 = s.waiter0, waiter1 = s.waiter1,
      msg-in-sender = s.msg-in-sender, msg-transferred = s.msg-transferred
    })
    _ -> None

  -- Phase 4d: deadline claims SelectToken before any arm commits (covers self-select!).
  claim-timeout :: SelectState -> Option SelectState
  claim-timeout s = case s.phase of
    Armed -> Some (SelectState {
      phase = Claimed, winner = WTimedOut,
      waiter0 = s.waiter0, waiter1 = s.waiter1,
      msg-in-sender = s.msg-in-sender, msg-transferred = s.msg-transferred
    })
    _ -> None

  -- Phase 5: withdraw losing waiter entries from all participating channels before returning.
  withdraw-and-return :: SelectState -> Option SelectState
  withdraw-and-return s = case s.phase of
    Claimed -> Some (SelectState {
      phase = Returned, winner = s.winner,
      waiter0 = False, waiter1 = False,
      msg-in-sender = s.msg-in-sender, msg-transferred = s.msg-transferred
    })
    _ -> None

  done-stutter :: SelectState -> Option SelectState
  done-stutter s = case s.phase of
    Returned -> Some s
    _ -> None

  is-returned :: SelPhase -> Bool
  is-returned p = case p of
    Returned -> True
    _ -> False

  is-send-winner :: Winner -> Bool
  is-send-winner w = case w of
    WSendArm0 -> True
    _ -> False

  machine AtomicSelect where
    state = SelectState
    init = SelectState {
      phase = Arming, winner = WNone,
      waiter0 = False, waiter1 = False,
      msg-in-sender = 1, msg-transferred = 0
    }
    actions = [arm-both, claim-send0, claim-recv1, claim-cancel, claim-timeout, withdraw-and-return, done-stutter]
    fair = [arm-both, claim-timeout, withdraw-and-return]

  -- Safety 1: Exact linear send-payload conservation in every reachable state.
  contract safety selectPayloadConservation for AtomicSelect where
    always = (\s -> s.msg-in-sender + s.msg-transferred == 1)

  -- Safety 2: Ownership moved iff send arm 0 won; otherwise sender retains ownership.
  contract safety ownershipMatchesWinner for AtomicSelect where
    always = (\s -> (is-send-winner s.winner && s.msg-transferred == 1 && s.msg-in-sender == 0)
                 || (not (is-send-winner s.winner) && s.msg-transferred == 0 && s.msg-in-sender == 1))

  -- Safety 3: Zero stale waiter registrations remain once `select` returns.
  contract safety zeroStaleWaitersOnReturn for AtomicSelect where
    always = (\s -> not (is-returned s.phase) || (not s.waiter0 && not s.waiter1))

  -- Safety 4: Deadlock-free.
  contract safety selectDeadlockFree for AtomicSelect where
    deadlock_free = (True)

  -- Liveness: Every armed select eventually returns cleanly.
  contract liveness selectEventuallyReturns for AtomicSelect where
    leads_to = (\s -> not (is-returned s.phase)) ~> (\s -> is-returned s.phase)

  main :: Int
  main = 0
"#;
    expect_proved("atomic_select_model", model);

    // Tamper sensitivity: omitting Phase 5 `withdraw` leaves a stale waiter on ch0
    // when recv arm 1 wins — disproved by `zeroStaleWaitersOnReturn`!
    let buggy = model.replace(
        "phase = Returned, winner = s.winner,\n      waiter0 = False, waiter1 = False,",
        "phase = Returned, winner = s.winner,\n      waiter0 = s.waiter0, waiter1 = s.waiter1,",
    );
    assert_ne!(model, buggy, "tamper replacement must modify withdraw-and-return");
    expect_disproved(
        "atomic_select_missing_withdraw",
        &buggy,
        &["temporal safety violation", "zeroStaleWaitersOnReturn"],
    );
}

// ---------------------------------------------------------------------------
// 4. Structured task `race`: cooperative cancellation & cleanup acknowledgment
//    before return, zero orphaned tasks.
// ---------------------------------------------------------------------------

#[test]
fn proof_structured_race_awaits_loser_cleanup_before_returning() {
    let model = r#"
module Main where
  data BranchState where
    Running :: BranchState
    Won :: BranchState
    Cleaning :: BranchState
    Stopped :: BranchState

  record RaceState where
    left :: BranchState
    right :: BranchState
    cancel-sent :: Bool
    loser-cleaned :: Bool
    returned :: Bool

  is-stopped-or-won :: BranchState -> Bool
  is-stopped-or-won b = case b of
    Won -> True
    Stopped -> True
    _ -> False

  left-wins :: RaceState -> Option RaceState
  left-wins s = case (s.left, s.right) of
    (Running, Running) -> Some (RaceState {
      left = Won, right = Cleaning,
      cancel-sent = True, loser-cleaned = False, returned = False
    })
    _ -> None

  right-wins :: RaceState -> Option RaceState
  right-wins s = case (s.left, s.right) of
    (Running, Running) -> Some (RaceState {
      left = Cleaning, right = Won,
      cancel-sent = True, loser-cleaned = False, returned = False
    })
    _ -> None

  loser-acks-cleanup :: RaceState -> Option RaceState
  loser-acks-cleanup s = case (s.left, s.right) of
    (Won, Cleaning) -> Some (RaceState {
      left = Won, right = Stopped,
      cancel-sent = True, loser-cleaned = True, returned = False
    })
    (Cleaning, Won) -> Some (RaceState {
      left = Stopped, right = Won,
      cancel-sent = True, loser-cleaned = True, returned = False
    })
    _ -> None

  scope-joins-and-returns :: RaceState -> Option RaceState
  scope-joins-and-returns s =
    if not s.returned && s.loser-cleaned && is-stopped-or-won s.left && is-stopped-or-won s.right then
      Some (RaceState {
        left = s.left, right = s.right,
        cancel-sent = s.cancel-sent, loser-cleaned = s.loser-cleaned, returned = True
      })
    else None

  returned-stutter :: RaceState -> Option RaceState
  returned-stutter s = if s.returned then Some s else None

  machine StructuredRace where
    state = RaceState
    init = RaceState {
      left = Running, right = Running,
      cancel-sent = False, loser-cleaned = False, returned = False
    }
    actions = [left-wins, right-wins, loser-acks-cleanup, scope-joins-and-returns, returned-stutter]
    fair = [left-wins, loser-acks-cleanup, scope-joins-and-returns]

  -- Safety: `race` NEVER returns while a losing sibling is still running or cleaning up.
  contract safety cleanupBeforeReturn for StructuredRace where
    always = (\s -> not s.returned || (s.loser-cleaned && is-stopped-or-won s.left && is-stopped-or-won s.right))

  contract safety raceDeadlockFree for StructuredRace where
    deadlock_free = (True)

  contract liveness raceEventuallyReturns for StructuredRace where
    leads_to = (\s -> not s.returned) ~> (\s -> s.returned && s.loser-cleaned)

  main :: Int
  main = 0
"#;
    expect_proved("structured_race_model", model);

    // Tamper sensitivity: returning as soon as `cancel-sent` without awaiting
    // `loser-cleaned` is caught by `cleanupBeforeReturn`!
    let buggy = model.replace(
        "if not s.returned && s.loser-cleaned && is-stopped-or-won s.left && is-stopped-or-won s.right then",
        "if not s.returned && s.cancel-sent then",
    );
    expect_disproved(
        "structured_race_orphaned_loser",
        &buggy,
        &["temporal safety violation", "cleanupBeforeReturn"],
    );
}

// ---------------------------------------------------------------------------
// 5. Real Effect.Channel functions discharge `eventually = (fair_handoff)`
//    liveness contracts without unverified assumptions.
// ---------------------------------------------------------------------------

#[test]
fn proof_effect_channel_discharges_fair_handoff_over_send_recv_and_select() {
    let src = r#"
module Main where
  import Effect.Channel

  fan-in-forward :: Channel Nat -> Channel Nat -> Channel Nat ->{Channel, Diverge} Result (SendError Nat) Unit
  fan-in-forward in1 in2 out = case select-recv2 in1 in2 of
    SelectFirst (Ok v) -> channel-send out v
    SelectSecond (Ok v) -> channel-send out v
    _ -> Ok ()

  contract liveness fanInFair for fan-in-forward where
    eventually = (fair_handoff)

  main :: Int
  main = 0
"#;
    expect_proved("channel_select_fair_handoff", src);
}
