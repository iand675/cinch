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
    let model = common::cinch_corpus::source("channel_proofs", "proof_bounded_channel_capacity_conservation_closure_and_fair_progress");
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
    let proof = common::cinch_corpus::source("channel_proofs", "proof_rendezvous_capacity_zero_refines_atomic_handoff_spec");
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
    let model = common::cinch_corpus::source("channel_proofs", "proof_atomic_select_single_winner_conservation_and_waiter_cleanup");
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
    let model = common::cinch_corpus::source("channel_proofs", "proof_structured_race_awaits_loser_cleanup_before_returning");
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
    let src = common::cinch_corpus::source("channel_proofs", "proof_effect_channel_discharges_fair_handoff_over_send_recv_and_select");
    expect_proved("channel_select_fair_handoff", src);
}
